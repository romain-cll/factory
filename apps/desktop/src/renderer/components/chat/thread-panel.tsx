import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { ChatMessage, type ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { ThreadHeader, type ThreadSession } from '@/components/chat/thread-header'

type Props = {
  root: ChatMessageData
  items: ChatMessageData[]
  sessions: ThreadSession[]
  activeSessionId: string | null
  onOpenSession: (id: string) => void
  composer: ReactNode
  resolveMention: (id: string) => string | null
  onClose: () => void
}

export function ThreadPanel({
  root,
  items,
  sessions,
  activeSessionId,
  onOpenSession,
  composer,
  resolveMention,
  onClose,
}: Props) {
  const { t } = useTranslation()

  return (
    <section className="flex min-h-0 min-w-0 flex-1 basis-2/5 flex-col">
      <ThreadHeader
        sessions={sessions}
        activeSessionId={activeSessionId}
        onOpenSession={onOpenSession}
        onClose={onClose}
      />
      <ChatView
        header={<ChatMessage {...root} resolveMention={resolveMention} />}
        items={items}
        empty={<p className="text-sm text-muted-foreground">{t('channels.thread.empty')}</p>}
        composer={composer}
        resolveMention={resolveMention}
      />
    </section>
  )
}
