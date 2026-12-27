import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { AppShell, AppShellContent, AppShellHeader } from '@/components/app-shell'
import { ChatHeader } from '@/components/chat/chat-header'
import { ChatMessage, type ChatMessageData } from '@/components/chat/chat-message'
import { ChatView } from '@/components/chat/chat-view'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'

type Props = {
  root: ChatMessageData
  items: ChatMessageData[]
  writing: boolean
  composer: ReactNode
  resolveMention: (id: string) => string | null
  onClose: () => void
}

export function ThreadPanel({
  root,
  items,
  writing,
  composer,
  resolveMention,
  onClose,
}: Props) {
  const { t } = useTranslation()

  return (
    <AppShell>
      <AppShellHeader className="border-b">
        <ChatHeader
          title={t('channels.thread.title')}
          actions={
            <Button
              variant="ghost"
              size="icon-md"
              onClick={onClose}
              aria-label={t('channels.thread.close')}
            >
              <Icon icon={CloseIcon} />
            </Button>
          }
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
