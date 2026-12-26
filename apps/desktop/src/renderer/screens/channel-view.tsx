import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate, useParams, useSearch } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { AppShell, AppShellContent, AppShellHeader } from '@/components/app-shell'
import { ChannelHeader } from '@/components/chat/channel-header'
import type { ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { Composer } from '@/components/chat/composer'
import { QuestionCard, answerOf } from '@/components/chat/question-card'
import { SessionPanel } from '@/components/chat/session-panel'
import { ThreadPanel } from '@/components/chat/thread-panel'
import { Resizable, ResizableHandle, ResizablePanel } from '@/components/ui/resizable'
import { Separator } from '@/components/ui/separator'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'
import { WsClient } from '@/lib/ws'

type ThreadRoot = Awaited<ReturnType<typeof api.listMessages>>[number]
type ThreadDetail = Awaited<ReturnType<typeof api.getThread>>
type Message = ThreadRoot['message']
type Session = components['schemas']['Session']
type Stream = { agentId: string; text: string }

export default function ChannelView() {
  const { t } = useTranslation()
  const { channelId } = useParams({ from: '/_app/channels/$channelId' })
  const search = useSearch({ from: '/_app/channels/$channelId' })
  const navigate = useNavigate()
  const authenticated = useSession((s) => s.authenticated)
  const queryClient = useQueryClient()
  const threadId = search.thread ?? null
  const sessionId = search.session ?? null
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
  const { data: members } = useQuery({
    queryKey: ['members'],
    queryFn: () => api.listMembers(),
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
  const { data: sessions } = useQuery({
    queryKey: ['sessions', threadId],
    queryFn: () => api.listSessions(threadId ?? ''),
    enabled: authenticated && threadId !== null,
    gcTime: 0,
  })
  const { data: session } = useQuery({
    queryKey: ['session', sessionId],
    queryFn: () => api.getSession(sessionId ?? ''),
    enabled: authenticated && sessionId !== null,
    gcTime: 0,
  })

  const upsertSession = (next: Session) => {
    queryClient.setQueryData(['session', next.id], next)
    if (!next.thread_root_id) return
    queryClient.setQueryData<Session[]>(['sessions', next.thread_root_id], (current) =>
      current?.map((item) => (item.id === next.id ? next : item)),
    )
  }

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

  const { mutate: note, isPending: noting } = useMutation({
    mutationFn: (text: string) => api.postSessionInput(sessionId ?? '', { text }),
    onSuccess: upsertSession,
  })

  const { mutate: answer, isPending: answering } = useMutation({
    mutationFn: (input: { sessionId: string; text: string }) =>
      api.postSessionAnswer(input.sessionId, { text: input.text }),
    onSuccess: upsertSession,
  })

  const { mutate: stop } = useMutation({
    mutationFn: () => api.stopSession(sessionId ?? ''),
    onSuccess: upsertSession,
  })

  useEffect(() => {
    if (!authenticated) return
    setStreams({})
    const drop = (id: string) =>
      setStreams((current) => {
        if (!(id in current)) return current
        const next = { ...current }
        delete next[id]
        return next
      })
    const client = new WsClient(
      () => api.wsUrl(),
      (event) => {
        if (event.type === 'session_delta') {
          if (event.channel_id !== channelId) return
          setStreams((current) => ({
            ...current,
            [event.session_id]: {
              agentId: event.agent_id,
              text: (current[event.session_id]?.text ?? '') + event.delta,
            },
          }))
          return
        }
        if (event.type === 'session_updated') {
          if (event.channel_id !== channelId) return
          const updated = event.session
          upsertSession(updated)
          if (updated.status !== 'running') drop(updated.id)
          return
        }
        if (event.type === 'message_updated') {
          if (event.channel_id !== channelId) return
          const incoming = event.message
          const rootId = incoming.thread_root_id ?? null
          if (rootId === null) {
            queryClient.setQueryData<ThreadRoot[]>(['threads', channelId], (current) =>
              current?.map((item) =>
                item.message.id === incoming.id ? { ...item, message: incoming } : item,
              ),
            )
            return
          }
          queryClient.setQueryData<ThreadDetail>(['thread', rootId], (current) =>
            current
              ? {
                  ...current,
                  replies: current.replies.map((item) =>
                    item.id === incoming.id ? incoming : item,
                  ),
                }
              : current,
          )
          return
        }
        if (event.type !== 'message_created' || event.channel_id !== channelId) return
        const incoming = event.message
        if (incoming.session_id) drop(incoming.session_id)
        const rootId = incoming.thread_root_id ?? null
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
  const mentionName = (id: string) =>
    agents?.find((agent) => agent.id === id)?.name ??
    members?.find((member) => member.id === id)?.name ??
    null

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

  const writing = new Set(
    (sessions ?? [])
      .filter((item) => item.status === 'running' && item.thread_root_id)
      .map((item) => item.thread_root_id as string),
  )
  const channelItems = (threads ?? []).map((item) => ({
    ...toData(item.message, item.reply_count),
    writing: writing.has(item.message.id),
  }))
  const openQuestion = (message: Message) =>
    message.kind === 'question' &&
    (sessions ?? []).some((item) => item.id === message.session_id && item.status === 'waiting_user')

  const threadItems = (thread?.replies ?? []).map((message) => {
    const sessionId = message.session_id
    if (message.kind !== 'question' || !sessionId) return { ...toData(message, 0) }
    return {
      ...toData(message, 0),
      body: '',
      card: (
        <QuestionCard
          question={message.body}
          answer={answerOf(message.payload)}
          open={openQuestion(message)}
          pending={answering}
          onAnswer={(text) => answer({ sessionId, text })}
        />
      ),
    }
  })
  const threadWriting = (sessions ?? []).some((item) => item.status === 'running')

  const channelName = channels?.find((channel) => channel.id === channelId)?.name ?? ''
  const threadSessions = (sessions ?? []).map((item) => ({
    id: item.id,
    agent: agentName(item.agent_id),
    status: item.status,
  }))

  const openThread = (rootId: string) =>
    navigate({ to: '/channels/$channelId', params: { channelId }, search: { thread: rootId } })
  const closeThread = () =>
    navigate({ to: '/channels/$channelId', params: { channelId }, search: {} })
  const openSession = (id: string) =>
    navigate({
      to: '/channels/$channelId',
      params: { channelId },
      search: { thread: threadId ?? undefined, session: id },
    })
  const closeSession = () =>
    navigate({
      to: '/channels/$channelId',
      params: { channelId },
      search: { thread: threadId ?? undefined },
    })

  const channelChat = (
    <AppShell>
      <AppShellHeader>
        <ChannelHeader name={channelName} />
      </AppShellHeader>
      <AppShellContent>
        <ChatView
          items={channelItems}
          empty={
            <>
              <p className="text-base font-medium">
                {t('channels.welcome', { channel: channelName })}
              </p>
              <p className="text-sm">{t('channels.empty')}</p>
            </>
          }
          composer={<Composer pending={posting} onSend={(body) => post(body)} />}
          resolveMention={mentionName}
          onOpenThread={openThread}
          activeThreadId={threadId}
        />
      </AppShellContent>
    </AppShell>
  )
  const threadChat =
    threadId && thread ? (
      <ThreadPanel
        root={toData(thread.thread.message, thread.thread.reply_count)}
        items={threadItems}
        sessions={threadSessions}
        activeSessionId={sessionId}
        writing={threadWriting}
        onOpenSession={openSession}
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
    ) : null
  const sessionChat =
    sessionId && session ? (
      <SessionPanel
        session={session}
        agent={agentName(session.agent_id)}
        stream={streams[session.id]?.text ?? ''}
        sending={noting}
        answering={answering}
        resolveMention={mentionName}
        onSend={(text) => note(text)}
        onAnswer={(text) => answer({ sessionId: session?.id ?? '', text })}
        onStop={() => stop()}
        onClose={closeSession}
      />
    ) : null

  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      <Resizable key={threadChat ? (threadId ?? 'thread') : 'channel'}>
        <ResizablePanel defaultSize={threadChat ? 35 : 100} minSize={20}>
          {channelChat}
        </ResizablePanel>
        {threadChat && (
          <>
            <ResizableHandle
              aria-label={t('channels.thread.resize')}
              className="thread-separator"
            />
            <ResizablePanel defaultSize={65} minSize={20}>
              {threadChat}
            </ResizablePanel>
          </>
        )}
      </Resizable>
      {sessionChat && (
        <>
          <Separator orientation="vertical" />
          {sessionChat}
        </>
      )}
    </div>
  )
}
