import { useQuery } from '@tanstack/react-query'
import { Link, useParams } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Tree, TreeGroup, TreeItem, TreeItemIndicator, TreeItemLabel } from '@/components/ui/tree'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

type Channel = Awaited<ReturnType<typeof api.listChannels>>[number]

type Node = {
  value: string
  label: string
  children?: Node[]
}

const toNode = (channel: Channel): Node => ({
  value: channel.id,
  label: channel.name ?? '',
})

function buildTree(channels: Channel[]): Node[] {
  const categories = channels.filter((channel) => channel.kind === 'category')
  const childrenOf = (id: string) => channels.filter((channel) => channel.parent_id === id).map(toNode)
  const loose = channels.filter(
    (channel) =>
      channel.kind !== 'category' && !categories.some((category) => category.id === channel.parent_id),
  )

  return [
    ...categories.map((category) => ({ ...toNode(category), children: childrenOf(category.id) })),
    ...loose.map(toNode),
  ]
}

function Items({ nodes }: { nodes: Node[] }) {
  return nodes.map((node) => (
    <TreeItem key={node.value} value={node.value}>
      <TreeItemLabel
        render={
          node.children ? undefined : (
            <Link to="/channels/$channelId" params={{ channelId: node.value }} />
          )
        }
      >
        {node.children && (
          <TreeItemIndicator>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true" className="size-3.5">
              <path d="m9 18 6-6-6-6" />
            </svg>
          </TreeItemIndicator>
        )}
        <span className="truncate">{node.label}</span>
      </TreeItemLabel>
      {node.children && (
        <TreeGroup>
          <Items nodes={node.children} />
        </TreeGroup>
      )}
    </TreeItem>
  ))
}

export function ChannelTree() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const params = useParams({ strict: false }) as { channelId?: string }
  const { data: channels } = useQuery({
    queryKey: ['channels'],
    queryFn: () => api.listChannels(),
    enabled: authenticated,
    gcTime: 0,
  })

  if (!channels) return null

  const nodes = buildTree(channels)
  if (nodes.length === 0) return <p className="px-2 py-1 text-sm text-neutral-400">{t('app.channels.empty')}</p>

  return (
    <Tree
      aria-label={t('app.nav.channels')}
      items={nodes}
      mode="none"
      current={params.channelId}
      defaultExpanded={nodes.filter((node) => node.children).map((node) => node.value)}
    >
      <Items nodes={nodes} />
    </Tree>
  )
}
