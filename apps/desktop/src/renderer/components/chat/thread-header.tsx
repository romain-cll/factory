import { useTranslation } from 'react-i18next'
import { SessionStatusDot } from '@/components/chat/session-status'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'
import { cn } from '@/lib/utils'
import type { components } from '@/api/schema'

type Status = components['schemas']['SessionStatus']

export type ThreadSession = {
  id: string
  agent: string
  status: Status
}

type Props = {
  sessions: ThreadSession[]
  activeSessionId?: string | null
  onOpenSession: (id: string) => void
  onClose: () => void
}

export function ThreadHeader({ sessions, activeSessionId, onOpenSession, onClose }: Props) {
  const { t } = useTranslation()

  return (
    <div className="flex shrink-0 flex-col gap-(--inset-sm) px-(--inset-md) py-(--inset-sm)">
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-sm font-medium text-foreground">
          {t('channels.thread.title')}
        </span>
        <Button variant="ghost" size="icon-sm" onClick={onClose} aria-label={t('channels.thread.close')}>
          <Icon icon={CloseIcon} />
        </Button>
      </div>
      {sessions.length > 0 && (
        <ul className="flex flex-wrap items-center gap-1">
          {sessions.map((session) => (
            <li key={session.id}>
              <Button
                variant="ghost"
                size="sm"
                className={cn(
                  `max-w-full rounded-md border border-border text-xs text-muted-foreground`,
                  session.id === activeSessionId && 'bg-foreground/10 text-foreground',
                )}
                onClick={() => onOpenSession(session.id)}
                aria-label={t('session.open', { agent: session.agent })}
              >
                <SessionStatusDot status={session.status} />
                <span className="truncate">{session.agent}</span>
              </Button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
