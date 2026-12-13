import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useParams } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { CreateChannelDialog } from '@/components/create-channel-dialog'
import { SidebarCategory, SidebarChannel } from '@/components/sidebar'
import { Tree } from '@/components/ui/tree'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

type Channel = Awaited<ReturnType<typeof api.listChannels>>[number]

type Group = {
  value: string
  label: string
  category: boolean
  children: { value: string; label: string }[]
}

function buildTree(channels: Channel[]): Group[] {
  const categories = channels.filter((channel) => channel.kind === 'category')
  const childrenOf = (id: string) =>
    channels
      .filter((channel) => channel.parent_id === id)
      .map((channel) => ({ value: channel.id, label: channel.name ?? '' }))
  const loose = channels.filter(
    (channel) =>
      channel.kind !== 'category' && !categories.some((category) => category.id === channel.parent_id),
  )

  return [
    ...categories.map((category) => ({
      value: category.id,
      label: category.name ?? '',
      category: true,
      children: childrenOf(category.id),
    })),
    ...loose.map((channel) => ({
      value: channel.id,
      label: channel.name ?? '',
      category: false,
      children: [],
    })),
  ]
}

export function ChannelTree() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const params = useParams({ strict: false }) as { channelId?: string }
  const [createIn, setCreateIn] = useState<string | null>(null)
  const { data: channels } = useQuery({
    queryKey: ['channels'],
    queryFn: () => api.listChannels(),
    enabled: authenticated,
    gcTime: 0,
  })

  if (!channels) return null

  const groups = buildTree(channels)
  if (groups.length === 0)
    return <p className="flex h-(--control-h-sm) items-center px-(--inset-md) text-sm text-faint-foreground">{t('app.channels.empty')}</p>

  return (
    <>
      <Tree
        aria-label={t('app.nav.channels')}
        items={groups}
        mode="none"
        current={params.channelId}
        defaultExpanded={groups.filter((group) => group.category).map((group) => group.value)}
      >
        {groups.map((group) =>
          !group.category ? (
            <SidebarChannel key={group.value} value={group.value} label={group.label} />
          ) : (
            <SidebarCategory
              key={group.value}
              value={group.value}
              label={group.label}
              onAddChannel={() => setCreateIn(group.value)}
            >
              {group.children.map((child) => (
                <SidebarChannel key={child.value} value={child.value} label={child.label} />
              ))}
            </SidebarCategory>
          ),
        )}
      </Tree>
      {createIn && <CreateChannelDialog categoryId={createIn} onClose={() => setCreateIn(null)} />}
    </>
  )
}
