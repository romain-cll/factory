import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { ChatMessage, type ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { Icon } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'
import { Separator } from '@/components/ui/separator'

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
    <aside className="flex min-h-0 basis-2/5 flex-col border-l border-border">
      <div className="flex items-center justify-between gap-2 px-(--inset-sm) py-(--inset-sm)">
        <span className="text-sm font-medium text-foreground">{t('channels.thread.title')}</span>
        <Button variant="ghost" size="sm" onClick={onClose} aria-label={t('channels.thread.close')}>
          <Icon icon={CloseIcon} />
        </Button>
      </div>
      <Separator />
      <ChatView
        header={<ChatMessage {...root} resolveMention={resolveMention} />}
        items={items}
        empty={<p className="text-sm text-muted-foreground">{t('channels.thread.empty')}</p>}
        composer={composer}
        resolveMention={resolveMention}
      />
    </aside>
  )
}
