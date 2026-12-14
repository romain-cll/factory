import { useEffect, useRef } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useParams } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Composer } from '@/components/chat/composer'
import { ThreadMessage } from '@/components/chat/thread-message'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'
import { WsClient } from '@/lib/ws'

type Message = Awaited<ReturnType<typeof api.listMessages>>[number]

export default function ChannelView() {
  const { t } = useTranslation()
  const { channelId } = useParams({ from: '/_app/channels/$channelId' })
  const authenticated = useSession((s) => s.authenticated)
  const queryClient = useQueryClient()
  const scroller = useRef<HTMLDivElement | null>(null)
  const queryKey = ['messages', channelId]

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
    const client = new WsClient(
      () => api.wsUrl(),
      (event) => {
        if (event.type !== 'message_created' || event.channel_id !== channelId) return
        const incoming = event.message
        if (incoming.thread_root_id !== null) return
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

  useEffect(() => {
    const element = scroller.current
    if (element) element.scrollTop = element.scrollHeight
  }, [count])

  const author = (message: Message) => {
    if (message.actor_agent_id) {
      const agent = agents?.find((item) => item.id === message.actor_agent_id)
      return agent?.name ?? t('channels.agent')
    }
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
                resolveMention={(id) => agents?.find((agent) => agent.id === id)?.name ?? null}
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
