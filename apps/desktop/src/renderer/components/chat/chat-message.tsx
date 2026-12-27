import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { ThreadIcon } from '@/components/ui/icons'
import { splitMentions } from '@/lib/mentions'

export type ChatMessageData = {
  id: string
  body: string
  author: string
  createdAt?: string
  streaming?: boolean
  thread?: number
  writing?: boolean
  footer?: ReactNode
  card?: ReactNode
}

type Props = ChatMessageData & {
  resolveMention: (id: string) => string | null
  onOpenThread?: (id: string) => void
  active?: boolean
}

export function ChatMessage({
  id,
  body,
  author,
  createdAt,
  streaming = false,
  thread = 0,
  writing = false,
  footer,
  card,
  resolveMention,
  onOpenThread,
  active = false,
}: Props) {
  const { t, i18n } = useTranslation()
  const date = createdAt ? new Date(createdAt) : null
  const today = new Date()
  const isToday =
    date !== null &&
    date.getFullYear() === today.getFullYear() &&
    date.getMonth() === today.getMonth() &&
    date.getDate() === today.getDate()
  const when = date
    ? new Intl.DateTimeFormat(
        i18n.language,
        isToday ? { timeStyle: 'short' } : { dateStyle: 'short', timeStyle: 'short' },
      ).format(date)
    : null
  const chunks = splitMentions(body, resolveMention, t('channels.agent'))
  const replies = thread > 0
  const threadLabel = writing
    ? t('channels.thread.writing')
    : replies
      ? t('channels.thread.openCount', { count: thread })
      : t('channels.thread.open')

  return (
    <article
      data-slot="chat-message"
      data-active={active ? 'true' : undefined}
      className="group flex gap-2 px-(--inset-md) data-[active]:bg-(--ui-muted)"
    >
      <Avatar>
        <AvatarFallback>{author.trim().charAt(0).toUpperCase()}</AvatarFallback>
      </Avatar>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2 py-[2px]">
          <span className="truncate text-sm font-medium">{author}</span>
          {createdAt && when && (
            <time dateTime={createdAt} className="shrink-0 text-xs text-(--ui-muted-foreground)">
              {when}
            </time>
          )}
        </div>
        {card ?? (
          <p className="text-sm break-words whitespace-pre-wrap">
            {chunks.map((chunk) =>
              chunk.mention ? (
                <span
                  key={chunk.key}
                  className="rounded-md bg-(--ui-muted) px-(--inset-sm) font-medium"
                >
                  {chunk.text}
                </span>
              ) : (
                <span key={chunk.key}>{chunk.text}</span>
              ),
            )}
            {streaming && (
              <span
                aria-hidden="true"
                className="ml-0.5 inline-block h-3.5 w-0.5 animate-pulse bg-current align-text-bottom"
              />
            )}
          </p>
        )}
        {footer}
        {onOpenThread && (
          <div className="mt-(--inset-sm) flex min-h-(--button-h-sm) items-center gap-(--inset-sm)">
            <Button
              variant="ghost"
              size={replies ? 'sm' : 'icon-sm'}
              onClick={() => onOpenThread(id)}
              aria-label={threadLabel}
            >
              <Icon icon={ThreadIcon} size="xs" className={writing ? 'animate-pulse' : ''} />
              {replies && <span className="text-xs tabular-nums">{thread}</span>}
            </Button>
          </div>
        )}
      </div>
    </article>
  )
}
