import { useState, type MouseEvent, type ReactNode } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Link, useLocation, useParams } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { CreateChannelDialog } from '@/components/create-channel-dialog'
import { DeleteChannelDialog } from '@/components/delete-channel-dialog'
import { RenameChannelDialog } from '@/components/rename-channel-dialog'
import { Icon } from '@/components/ui/icon'
import { AgentsIcon, LogsIcon } from '@/components/ui/icons'
import { Menu, MenuContent, MenuContextTrigger, MenuItem, MenuSeparator } from '@/components/ui/menu'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'
import { SidebarCategory, SidebarChannel } from './sidebar-tree'
import { SidebarTree, SidebarTreeItem, SidebarTreeItemLabel, SidebarTreeSection } from './tree'

type Channel = Awaited<ReturnType<typeof api.listChannels>>[number]

type Row = { value: string; label: string; kind: 'category' | 'channel'; children?: Row[] }
type Node = { id: string; kind: 'category' | 'channel'; parentId: string | null; label: string }

function buildTree(channels: Channel[]) {
  const categories = channels.filter((channel) => channel.kind === 'category')
  const categoryIds = new Set(categories.map((category) => category.id))
  const childrenOf = (id: string) =>
    channels
      .filter((channel) => channel.parent_id === id)
      .map<Row>((channel) => ({
        value: channel.id,
        label: channel.name ?? '',
        kind: 'channel',
      }))
  const orphans = channels
    .filter((channel) => channel.kind === 'channel' && !categoryIds.has(channel.parent_id ?? ''))
    .map<Row>((channel) => ({
      value: channel.id,
      label: channel.name ?? '',
      kind: 'channel',
    }))
  const groups = categories.map<Row>((category) => ({
    value: category.id,
    label: category.name ?? '',
    kind: 'category',
    children: childrenOf(category.id),
  }))
  const index = new Map<string, Node>(
    channels.map((channel) => [
      channel.id,
      {
        id: channel.id,
        kind: channel.kind === 'category' ? 'category' : 'channel',
        parentId: channel.parent_id ?? null,
        label: channel.name ?? '',
      },
    ]),
  )
  return { rows: [...orphans, ...groups], orphans, groups, index }
}

function NavRow({ to, icon, children }: { to: '/logs' | '/agents'; icon: ReactNode; children: ReactNode }) {
  return (
    <SidebarTreeItem value={to} data-sidebar-nav>
      <SidebarTreeItemLabel render={<Link to={to} />}>
        {icon}
        <span className="truncate">{children}</span>
      </SidebarTreeItemLabel>
    </SidebarTreeItem>
  )
}

export function SidebarNavigation() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const params = useParams({ strict: false }) as { channelId?: string }
  const { pathname } = useLocation()
  const [target, setTarget] = useState<Node | null>(null)
  const [create, setCreate] = useState<{ kind: 'category' | 'channel'; parentId: string | null } | null>(null)
  const [renaming, setRenaming] = useState<Node | null>(null)
  const [removal, setRemoval] = useState<Node | null>(null)
  const [toggled, setToggled] = useState<string[] | null>(null)
  const { data: channels } = useQuery({
    queryKey: ['channels'],
    queryFn: () => api.listChannels(),
    enabled: authenticated,
    gcTime: 0,
  })

  if (!channels) return null

  const { rows, orphans, groups, index } = buildTree(channels)
  const categories = groups.map((row) => row.value)
  const items = [
    { value: '/logs', label: t('app.nav.logs') },
    { value: '/agents', label: t('app.nav.agents') },
    ...rows,
  ]
  const onContextMenu = (event: MouseEvent<HTMLDivElement>) => {
    if ((event.target as HTMLElement).closest('[data-sidebar-nav]')) {
      event.preventDefault()
      event.stopPropagation()
      return
    }
    const row = (event.target as HTMLElement).closest('[data-channel-id]')
    const id = row?.getAttribute('data-channel-id')
    setTarget((id && index.get(id)) || null)
  }

  const onAction = (value: string) => {
    if (value === 'category') setCreate({ kind: 'category', parentId: null })
    if (value === 'channel')
      setCreate({
        kind: 'channel',
        parentId: target?.kind === 'category' ? target.id : (target?.parentId ?? null),
      })
    if (value === 'rename' && target) setRenaming(target)
    if (value === 'delete' && target) setRemoval(target)
  }

  return (
    <>
      <Menu onAction={onAction}>
        <MenuContextTrigger className="flex min-h-0 flex-1 flex-col">
          <div
            className="flex min-h-0 flex-1 flex-col overflow-y-auto p-(--inset-md)"
            onContextMenuCapture={onContextMenu}
          >
            <SidebarTree
              aria-label={t('app.nav.standard')}
              items={items}
              mode="none"
              current={params.channelId ?? pathname}
              expanded={toggled ?? categories}
              onExpandedChange={setToggled}
            >
              <SidebarTreeSection>
                <NavRow to="/logs" icon={<Icon icon={LogsIcon} size="xs" />}>
                  {t('app.nav.logs')}
                </NavRow>
                <NavRow to="/agents" icon={<Icon icon={AgentsIcon} size="xs" />}>
                  {t('app.nav.agents')}
                </NavRow>
              </SidebarTreeSection>
              {rows.length === 0 ? (
                <p className="m-0 flex h-(--control-h-sm) items-center text-sm text-(--ui-muted-foreground)">
                  {t('app.channels.empty')}
                </p>
              ) : (
                <>
                  {orphans.length > 0 && (
                    <SidebarTreeSection>
                      {orphans.map((row) => (
                        <SidebarChannel key={row.value} value={row.value} label={row.label} />
                      ))}
                    </SidebarTreeSection>
                  )}
                  {groups.map((row) => (
                    <SidebarCategory
                      key={row.value}
                      value={row.value}
                      label={row.label}
                      onAddChannel={() => setCreate({ kind: 'channel', parentId: row.value })}
                    >
                      {row.children?.map((child) => (
                        <SidebarChannel key={child.value} value={child.value} label={child.label} />
                      ))}
                    </SidebarCategory>
                  ))}
                </>
              )}
            </SidebarTree>
          </div>
        </MenuContextTrigger>
        <MenuContent>
          <MenuItem value="category">{t('channels.menu.category')}</MenuItem>
          <MenuItem value="channel">{t('channels.menu.channel')}</MenuItem>
          {target && (
            <>
              <MenuSeparator />
              <MenuItem value="rename">{t('channels.menu.rename')}</MenuItem>
              <MenuItem value="delete" destructive>
                {t(
                  target.kind === 'category'
                    ? 'channels.menu.deleteCategory'
                    : 'channels.menu.deleteChannel',
                )}
              </MenuItem>
            </>
          )}
        </MenuContent>
      </Menu>
      {create && (
        <CreateChannelDialog
          kind={create.kind}
          parentId={create.parentId}
          onClose={() => setCreate(null)}
          onCreated={(created) =>
            setToggled((previous) => [
              ...new Set([
                ...(previous ?? categories),
                created.id,
                ...(created.parent_id ? [created.parent_id] : []),
              ]),
            ])
          }
        />
      )}
      {renaming && (
        <RenameChannelDialog
          id={renaming.id}
          kind={renaming.kind}
          name={renaming.label}
          onClose={() => setRenaming(null)}
        />
      )}
      {removal && (
        <DeleteChannelDialog
          id={removal.id}
          kind={removal.kind}
          name={removal.label}
          onClose={() => setRemoval(null)}
        />
      )}
    </>
  )
}
