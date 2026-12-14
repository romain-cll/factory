import { useTranslation } from 'react-i18next'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'
import { splitMentions } from '@/lib/mentions'

type Props = {
  body: string
  author: string
  createdAt?: string
  streaming?: boolean
  resolveMention: (id: string) => string | null
}

export function ThreadMessage({ body, author, createdAt, streaming = false, resolveMention }: Props) {
  const { t, i18n } = useTranslation()
  const when = createdAt
    ? new Intl.DateTimeFormat(i18n.language, {
        dateStyle: 'short',
        timeStyle: 'short',
      }).format(new Date(createdAt))
    : null
  const chunks = splitMentions(body, resolveMention, t('channels.agent'))

  return (
    <article className="flex gap-2">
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
        </div>
        <p className="text-sm break-words whitespace-pre-wrap text-muted-foreground">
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
      </div>
    </article>
  )
}
