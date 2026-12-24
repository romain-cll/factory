import { useQuery } from '@tanstack/react-query'
import { Navigate } from '@tanstack/react-router'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

export default function ChannelsIndex() {
  const authenticated = useSession((s) => s.authenticated)
  const { data: channels } = useQuery({
    queryKey: ['channels'],
    queryFn: () => api.listChannels(),
    enabled: authenticated,
    gcTime: 0,
  })
  const firstChannel = channels?.find((channel) => channel.kind === 'channel')

  if (!firstChannel) return null

  return <Navigate to="/channels/$channelId" params={{ channelId: firstChannel.id }} replace />
}
