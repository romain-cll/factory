import { useTranslation } from 'react-i18next'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'

type Props = {
  body: string
  author: string
  createdAt: string
}

export function ThreadMessage({ body, author, createdAt }: Props) {
  const { i18n } = useTranslation()
  const when = new Intl.DateTimeFormat(i18n.language, {
    dateStyle: 'short',
    timeStyle: 'short',
  }).format(new Date(createdAt))

  return (
    <article className="flex gap-2">
      <Avatar>
        <AvatarFallback>{author.trim().charAt(0).toUpperCase()}</AvatarFallback>
      </Avatar>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <span className="truncate text-sm font-medium text-neutral-900">{author}</span>
          <time dateTime={createdAt} className="shrink-0 text-xs text-neutral-400">
            {when}
          </time>
        </div>
        <p className="text-sm break-words whitespace-pre-wrap text-neutral-700">{body}</p>
      </div>
    </article>
  )
}
