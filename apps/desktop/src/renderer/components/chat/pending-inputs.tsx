import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'

type Entry = components['schemas']['Entry']
type Input = Extract<Entry, { role: 'user' }>

type Props = {
  entries: Entry[]
  onRemove: (id: string) => void
}

export function PendingInputs({ entries, onRemove }: Props) {
  const { t } = useTranslation()
  const queued = entries.filter((entry): entry is Input => entry.role === 'user')
  if (queued.length === 0) return null

  return (
    <section
      aria-label={t('session.queue.title')}
      className="mx-(--inset-md) mb-(--inset-sm) flex flex-col gap-1 rounded-lg border border-border p-(--inset-sm)"
    >
      <span className="text-2xs font-medium tracking-wide text-faint-foreground uppercase">
        {t('session.queue.title')}
      </span>
      <ul className="flex flex-col gap-1">
        {queued.map((entry) => (
          <li key={entry.id} className="flex items-start gap-2">
            <p className="min-w-0 flex-1 text-xs break-words whitespace-pre-wrap text-muted-foreground">
              {entry.text}
            </p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => onRemove(entry.id)}
              aria-label={t('session.queue.remove')}
            >
              <Icon icon={CloseIcon} size="xs" />
            </Button>
          </li>
        ))}
      </ul>
    </section>
  )
}
