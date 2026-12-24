import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { AppShell, AppShellContent, AppShellHeader } from '@/components/app-shell'
import { ChatMessage, type ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { ThreadHeader, type ThreadSession } from '@/components/chat/thread-header'

type Props = {
  root: ChatMessageData
  items: ChatMessageData[]
  sessions: ThreadSession[]
  activeSessionId: string | null
  writing: boolean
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
  writing,
  onOpenSession,
  composer,
  resolveMention,
  onClose,
}: Props) {
  const { t } = useTranslation()

  return (
    <AppShell>
      <AppShellHeader>
        <ThreadHeader
          sessions={sessions}
          activeSessionId={activeSessionId}
          onOpenSession={onOpenSession}
          onClose={onClose}
        />
      </AppShellHeader>
      <AppShellContent>
        <ChatView
          header={<ChatMessage {...root} resolveMention={resolveMention} />}
          items={items}
          empty={<p className="text-sm">{t('channels.thread.empty')}</p>}
          notice={
            writing ? (
              <p aria-live="polite" className="px-(--inset-md) py-(--inset-sm) text-xs">
                {t('channels.thread.writing')}
              </p>
            ) : null
          }
          composer={composer}
          resolveMention={resolveMention}
        />
      </AppShellContent>
    </AppShell>
  )
}
