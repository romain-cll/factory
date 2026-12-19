import { useState, type MouseEvent } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useParams } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { CreateChannelDialog } from '@/components/create-channel-dialog'
import { DeleteChannelDialog } from '@/components/delete-channel-dialog'
import { RenameChannelDialog } from '@/components/rename-channel-dialog'
import { SidebarCategory, SidebarChannel } from '@/components/sidebar'
import { Menu, MenuContent, MenuContextTrigger, MenuItem, MenuSeparator } from '@/components/ui/menu'
import { Tree } from '@/components/ui/tree'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

type Channel = Awaited<ReturnType<typeof api.listChannels>>[number]

type Row = { value: string; label: string; kind: 'category' | 'channel'; children: Row[] }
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
        children: [],
      }))
  const orphans = channels
    .filter((channel) => channel.kind === 'channel' && !categoryIds.has(channel.parent_id ?? ''))
    .map<Row>((channel) => ({
      value: channel.id,
      label: channel.name ?? '',
      kind: 'channel',
      children: [],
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
  return { rows: [...orphans, ...groups], index }
}

export function ChannelTree() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const params = useParams({ strict: false }) as { channelId?: string }
  const [target, setTarget] = useState<Node | null>(null)
  const [create, setCreate] = useState<{ kind: 'category' | 'channel'; parentId: string | null } | null>(
    null,
  )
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

  const { rows, index } = buildTree(channels)
  const categories = rows.filter((row) => row.kind === 'category').map((row) => row.value)
  const onContextMenu = (event: MouseEvent<HTMLDivElement>) => {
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
            {rows.length === 0 ? (
              <p className="flex h-(--control-h-sm) items-center text-sm text-faint-foreground">
                {t('app.channels.empty')}
              </p>
            ) : (
              <Tree
                aria-label={t('app.nav.channels')}
                className="gap-(--inset-md)"
                items={rows}
                mode="none"
                current={params.channelId}
                expanded={toggled ?? categories}
                onExpandedChange={setToggled}
              >
                {rows.map((row) =>
                  row.kind === 'channel' ? (
                    <SidebarChannel key={row.value} value={row.value} label={row.label} />
                  ) : (
                    <SidebarCategory
                      key={row.value}
                      value={row.value}
                      label={row.label}
                      onAddChannel={() => setCreate({ kind: 'channel', parentId: row.value })}
                    >
                      {row.children.map((child) => (
                        <SidebarChannel key={child.value} value={child.value} label={child.label} />
                      ))}
                    </SidebarCategory>
                  ),
                )}
              </Tree>
            )}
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
