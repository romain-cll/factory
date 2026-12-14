import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate, useParams, useSearch } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import type { ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { Composer } from '@/components/chat/composer'
import { ThreadPanel } from '@/components/chat/thread-panel'
import { Separator } from '@/components/ui/separator'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'
import { WsClient } from '@/lib/ws'

type ThreadRoot = Awaited<ReturnType<typeof api.listMessages>>[number]
type ThreadDetail = Awaited<ReturnType<typeof api.getThread>>
type Message = ThreadRoot['message']
type Stream = { agentId: string; threadRootId: string | null; text: string }

export default function ChannelView() {
  const { t } = useTranslation()
  const { channelId } = useParams({ from: '/_app/channels/$channelId' })
  const search = useSearch({ from: '/_app/channels/$channelId' })
  const navigate = useNavigate()
  const authenticated = useSession((s) => s.authenticated)
  const queryClient = useQueryClient()
  const threadId = search.thread ?? null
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
  const { data: threads } = useQuery({
    queryKey: ['threads', channelId],
    queryFn: () => api.listMessages(channelId),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: thread } = useQuery({
    queryKey: ['thread', threadId],
    queryFn: () => api.getThread(threadId ?? ''),
    enabled: authenticated && threadId !== null,
    gcTime: 0,
  })

  const bumpReplies = (rootId: string, delta: number) => {
    queryClient.setQueryData<ThreadRoot[]>(['threads', channelId], (current) =>
      current?.map((item) =>
        item.message.id === rootId ? { ...item, reply_count: item.reply_count + delta } : item,
      ),
    )
  }

  const { mutate: post, isPending: posting } = useMutation({
    mutationFn: (body: string) => api.postMessage(channelId, { body, thread_root_id: null }),
    onSuccess: (message) => {
      queryClient.setQueryData<ThreadRoot[]>(['threads', channelId], (current) =>
        current
          ? [
              ...current.filter((item) => item.message.id !== message.id),
              { message, reply_count: 0 },
            ]
          : [{ message, reply_count: 0 }],
      )
    },
  })

  const { mutate: reply, isPending: replying } = useMutation({
    mutationFn: (body: string) => api.postMessage(channelId, { body, thread_root_id: threadId }),
    onSuccess: (message) => {
      queryClient.setQueryData<ThreadDetail>(['thread', threadId], (current) =>
        current
          ? {
              ...current,
              replies: [...current.replies.filter((item) => item.id !== message.id), message],
            }
          : current,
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
          if (event.channel_id !== channelId) return
          setStreams((current) => ({
            ...current,
            [event.run_id]: {
              agentId: event.agent_id,
              threadRootId: event.thread_root_id ?? null,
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
        const rootId = incoming.thread_root_id ?? null
        if (incoming.run_id) drop(incoming.run_id)
        if (rootId === null) {
          queryClient.setQueryData<ThreadRoot[]>(['threads', channelId], (current) =>
            current
              ? [
                  ...current.filter((item) => item.message.id !== incoming.id),
                  {
                    message: incoming,
                    reply_count:
                      current.find((item) => item.message.id === incoming.id)?.reply_count ?? 0,
                  },
                ]
              : [{ message: incoming, reply_count: 0 }],
          )
          return
        }
        queryClient.setQueryData<ThreadDetail>(['thread', threadId], (current) =>
          current && current.thread.message.id === rootId
            ? {
                ...current,
                replies: [...current.replies.filter((item) => item.id !== incoming.id), incoming],
              }
            : current,
        )
        bumpReplies(rootId, 1)
      },
    )
    client.connect()
    client.subscribe(channelId)
    return () => client.close()
  }, [authenticated, channelId, queryClient, threadId])

  const agentName = (id: string) => agents?.find((agent) => agent.id === id)?.name ?? t('channels.agent')
  const mentionName = (id: string) => agents?.find((agent) => agent.id === id)?.name ?? null

  const author = (message: Message) => {
    if (message.actor_agent_id) return agentName(message.actor_agent_id)
    if (message.actor_account_id && message.actor_account_id === account?.id) return t('channels.human')
    return t('channels.member')
  }

  const toData = (message: Message, replies: number): ChatMessageData => ({
    id: message.id,
    body: message.body,
    author: author(message),
    createdAt: message.created_at,
    thread: replies,
  })

  const streaming = (scope: string | null): ChatMessageData[] =>
    Object.entries(streams)
      .filter(([, stream]) => stream.threadRootId === scope)
      .map(([runId, stream]) => ({
        id: runId,
        body: stream.text,
        author: agentName(stream.agentId),
        streaming: true,
      }))

  const channelName = channels?.find((channel) => channel.id === channelId)?.name ?? ''
  const writing = new Set(
    Object.values(streams)
      .map((stream) => stream.threadRootId)
      .filter((rootId) => rootId !== null),
  )
  const channelItems = [
    ...(threads ?? []).map((item) => ({
      ...toData(item.message, item.reply_count),
      writing: writing.has(item.message.id),
    })),
    ...streaming(null),
  ]
  const threadItems = [
    ...(thread?.replies ?? []).map((message) => toData(message, 0)),
    ...streaming(threadId),
  ]

  const openThread = (rootId: string) =>
    navigate({ to: '/channels/$channelId', params: { channelId }, search: { thread: rootId } })
  const closeThread = () =>
    navigate({ to: '/channels/$channelId', params: { channelId }, search: {} })

  return (
    <div className="flex min-h-0 flex-1 gap-(--inset-md)">
      <ChatView
        items={channelItems}
        empty={
          <>
            <p className="text-base font-medium text-foreground">
              {t('channels.welcome', { channel: channelName })}
            </p>
            <p className="text-sm text-muted-foreground">{t('channels.empty')}</p>
          </>
        }
        composer={<Composer pending={posting} onSend={(body) => post(body)} />}
        resolveMention={mentionName}
        onOpenThread={openThread}
      />
      {threadId && thread && (
        <>
          <Separator orientation="vertical" />
          <ThreadPanel
            root={toData(thread.thread.message, thread.thread.reply_count)}
            items={threadItems}
            composer={
              <Composer
                pending={replying}
                onSend={(body) => reply(body)}
                placeholder={t('channels.thread.placeholder')}
              />
            }
            resolveMention={mentionName}
            onClose={closeThread}
          />
        </>
      )}
    </div>
  )
}
