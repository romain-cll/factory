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
}: Props) {
  const { t, i18n } = useTranslation()
  const when = createdAt
    ? new Intl.DateTimeFormat(i18n.language, {
        dateStyle: 'short',
        timeStyle: 'short',
      }).format(new Date(createdAt))
    : null
  const chunks = splitMentions(body, resolveMention, t('channels.agent'))
  const replies = thread > 0
  const visible = replies || writing
  const threadLabel = writing
    ? t('channels.thread.writing')
    : replies
      ? t('channels.thread.openCount', { count: thread })
      : t('channels.thread.open')

  return (
    <article className="group flex gap-2 p-(--inset-md) hover:bg-foreground/10">
      <Avatar>
        <AvatarFallback>{author.trim().charAt(0).toUpperCase()}</AvatarFallback>
      </Avatar>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <span className="truncate text-sm font-medium text-foreground">{author}</span>
          {createdAt && when && (
            <time dateTime={createdAt} className="shrink-0 text-xs text-faint-foreground">
              {when}
            </time>
          )}
          {onOpenThread && (
            <Button
              variant="ghost"
              size={replies ? 'sm' : 'icon-sm'}
              className={
                visible
                  ? 'ml-auto shrink-0'
                  : 'ml-auto shrink-0 opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100'
              }
              onClick={() => onOpenThread(id)}
              aria-label={threadLabel}
            >
              <Icon icon={ThreadIcon} size="xs" className={writing ? 'animate-pulse' : ''} />
              {replies && <span className="text-xs tabular-nums">{thread}</span>}
            </Button>
          )}
        </div>
        {card ?? (
          <p className="text-sm break-words whitespace-pre-wrap text-foreground">
            {chunks.map((chunk) =>
              chunk.mention ? (
                <span
                  key={chunk.key}
                  className="rounded-sm bg-foreground/10 px-(--inset-sm) font-medium text-foreground"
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
      </div>
    </article>
  )
}
