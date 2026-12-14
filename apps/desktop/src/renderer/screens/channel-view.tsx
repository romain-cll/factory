import { useEffect, useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useParams } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Composer } from '@/components/chat/composer'
import { ThreadMessage } from '@/components/chat/thread-message'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'
import { WsClient } from '@/lib/ws'

type Message = Awaited<ReturnType<typeof api.listMessages>>[number]
type Stream = { agentId: string; text: string }

export default function ChannelView() {
  const { t } = useTranslation()
  const { channelId } = useParams({ from: '/_app/channels/$channelId' })
  const authenticated = useSession((s) => s.authenticated)
  const queryClient = useQueryClient()
  const scroller = useRef<HTMLDivElement | null>(null)
  const queryKey = ['messages', channelId]
  const [streams, setStreams] = useState<Record<string, Stream>>({})

  const { data: channels } = useQuery({
    queryKey: ['channels'],
    queryFn: () => api.listChannels(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: account } = useQuery({
    queryKey: ['me'],
    queryFn: () => api.me(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: agents } = useQuery({
    queryKey: ['agents'],
    queryFn: () => api.listAgents(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: messages } = useQuery({
    queryKey,
    queryFn: () => api.listMessages(channelId),
    enabled: authenticated,
    gcTime: 0,
  })

  const { mutate: post, isPending } = useMutation({
    mutationFn: (body: string) => api.postMessage(channelId, { body, thread_root_id: null }),
    onSuccess: (message) => {
      queryClient.setQueryData<Message[]>(queryKey, (current) =>
        current ? [...current.filter((item) => item.id !== message.id), message] : [message],
      )
    },
  })

  useEffect(() => {
    if (!authenticated) return
    setStreams({})
    const drop = (runId: string) =>
      setStreams((current) => {
        if (!(runId in current)) return current
        const next = { ...current }
        delete next[runId]
        return next
      })
    const client = new WsClient(
      () => api.wsUrl(),
      (event) => {
        if (event.type === 'run_delta') {
          if (event.channel_id !== channelId || event.thread_root_id !== null) return
          setStreams((current) => ({
            ...current,
            [event.run_id]: {
              agentId: event.agent_id,
              text: (current[event.run_id]?.text ?? '') + event.delta,
            },
          }))
          return
        }
        if (event.type === 'run_updated') {
          if (event.channel_id !== channelId) return
          if (event.run.status === 'failed' || event.run.status === 'cancelled') drop(event.run.id)
          return
        }
        if (event.type !== 'message_created' || event.channel_id !== channelId) return
        const incoming = event.message
        if (incoming.thread_root_id !== null) return
        if (incoming.run_id) drop(incoming.run_id)
        queryClient.setQueryData<Message[]>(queryKey, (current) =>
          current ? [...current.filter((item) => item.id !== incoming.id), incoming] : [incoming],
        )
      },
    )
    client.connect()
    client.subscribe(channelId)
    return () => client.close()
  }, [authenticated, channelId, queryClient])

  const channelName = channels?.find((channel) => channel.id === channelId)?.name ?? ''
  const count = messages?.length ?? 0
  const ongoing = Object.entries(streams)
  const streamed = ongoing.reduce((total, [, stream]) => total + stream.text.length, 0)

  useEffect(() => {
    const element = scroller.current
    if (element) element.scrollTop = element.scrollHeight
  }, [count, streamed])

  const agentName = (id: string) => agents?.find((agent) => agent.id === id)?.name ?? t('channels.agent')
  const mentionName = (id: string) => agents?.find((agent) => agent.id === id)?.name ?? null

  const author = (message: Message) => {
    if (message.actor_agent_id) return agentName(message.actor_agent_id)
    if (message.actor_account_id && message.actor_account_id === account?.id) return t('channels.human')
    return t('channels.member')
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col gap-2">
      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
        {count === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-1 text-center">
            <p className="text-base font-medium text-foreground">
              {t('channels.welcome', { channel: channelName })}
            </p>
            <p className="text-sm text-muted-foreground">{t('channels.empty')}</p>
          </div>
        ) : (
          <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 pt-(--inset-lg) pb-(--inset-md)">
            {(messages ?? []).map((message) => (
              <ThreadMessage
                key={message.id}
                body={message.body}
                author={author(message)}
                createdAt={message.created_at}
                resolveMention={mentionName}
              />
            ))}
            {ongoing.map(([runId, stream]) => (
              <ThreadMessage
                key={runId}
                body={stream.text}
                author={agentName(stream.agentId)}
                streaming
                resolveMention={mentionName}
              />
            ))}
          </div>
        )}
      </div>
      <Composer pending={isPending} onSend={(body) => post(body)} />
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-0 top-0 h-5 bg-gradient-to-b from-background to-transparent"
      />
    </div>
  )
}
