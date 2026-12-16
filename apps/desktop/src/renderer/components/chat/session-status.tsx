import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { translateError } from '@/lib/errors'
import { cn } from '@/lib/utils'

type Status = components['schemas']['SessionStatus']

const labels = {
  queued: 'session.status.queued',
  running: 'session.status.running',
  waiting_user: 'session.status.waitingUser',
  done: 'session.status.done',
  failed: 'session.status.failed',
  cancelled: 'session.status.cancelled',
} as const satisfies Record<Status, string>

const dots: Record<Status, string> = {
  queued: `bg-faint-foreground`,
  running: `bg-primary animate-pulse`,
  waiting_user: `bg-success`,
  done: `bg-faint-foreground`,
  failed: `bg-destructive`,
  cancelled: `bg-faint-foreground`,
}

export function SessionStatusDot({ status }: { status: Status }) {
  return <span aria-hidden="true" className={cn(`size-1.5 shrink-0 rounded-full`, dots[status])} />
}

type Props = {
  status: Status
  errorCode?: string | null
  className?: string
}

export function SessionStatusBadge({ status, errorCode, className }: Props) {
  const { t } = useTranslation()
  const label = status === 'failed' && errorCode ? translateError(errorCode) : t(labels[status])

  return (
    <span className={cn(`inline-flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground`, className)}>
      <SessionStatusDot status={status} />
      <span className="truncate">{label}</span>
    </span>
  )
}
