import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { ChatMessage, type ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { ThreadHeader } from '@/components/chat/thread-header'

type Props = {
  root: ChatMessageData
  items: ChatMessageData[]
  composer: ReactNode
  resolveMention: (id: string) => string | null
  onClose: () => void
}

export function ThreadPanel({ root, items, composer, resolveMention, onClose }: Props) {
  const { t } = useTranslation()

  return (
    <section className="flex min-h-0 basis-2/5 flex-col">
      <ThreadHeader onClose={onClose} />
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
