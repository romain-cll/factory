import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { ChatMessage } from '@/components/chat/chat-message'
import { Composer } from '@/components/chat/composer'
import { PendingInputs } from '@/components/chat/pending-inputs'
import { QuestionCard, textArg } from '@/components/chat/question-card'
import { SessionStatusBadge } from '@/components/chat/session-status'
import { ToolActivity } from '@/components/chat/tool-activity'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { CloseIcon, StopIcon } from '@/components/ui/icons'
import { splitMentions } from '@/lib/mentions'

type Session = components['schemas']['Session']
type Entry = components['schemas']['Entry']
type Result = Extract<Entry, { role: 'tool' }>

const isResult = (entry: Entry): entry is Result => entry.role === 'tool'

const isLive = (session: Session) =>
  session.status === 'running' || session.status === 'waiting_user'

type Props = {
  session: Session
  agent: string
  stream: string
  sending: boolean
  answering: boolean
  resolveMention: (id: string) => string | null
  onSend: (text: string) => void
  onAnswer: (text: string) => void
  onStop: () => void
  onClose: () => void
}

export function SessionPanel({
  session,
  agent,
  stream,
  sending,
  answering,
  resolveMention,
  onSend,
  onAnswer,
  onStop,
  onClose,
}: Props) {
  const { t } = useTranslation()
  const entries = session.transcript.entries
  const results = new Map(entries.filter(isResult).map((entry) => [entry.call_id, entry]))
  const open = entries
    .flatMap((entry) => (entry.role === 'assistant' ? (entry.calls ?? []) : []))
    .find((call) => !results.has(call.id))
  const question = session.status === 'waiting_user' ? open : undefined

  return (
    <section className="flex min-h-0 min-w-0 flex-1 flex-col border-l">
      <header className="flex shrink-0 items-center gap-2 px-(--inset-md) py-(--inset-sm)">
        <span className="truncate text-sm font-medium">{agent}</span>
        <SessionStatusBadge
          status={session.status}
          errorCode={session.error_code}
          className="ml-auto"
        />
        {isLive(session) && (
          <Button variant="ghost" size="icon-sm" onClick={onStop} aria-label={t('session.stop')}>
            <Icon icon={StopIcon} />
          </Button>
        )}
        <Button variant="ghost" size="icon-sm" onClick={onClose} aria-label={t('session.close')}>
          <Icon icon={CloseIcon} />
        </Button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="flex flex-col gap-(--inset-sm) py-(--inset-md)">
          {entries.map((entry) => {
            if (entry.role === 'user') {
              return (
                <div
                  key={entry.id}
                  className="mx-(--inset-md) rounded-xl border bg-(--ui-muted) p-(--inset-md)"
                >
                  <p className="text-[length:var(--font-size)] font-medium tracking-wide uppercase">
                    {t('session.input')}
                  </p>
                  <p className="text-sm break-words whitespace-pre-wrap">
                    {splitMentions(entry.text, resolveMention, t('channels.agent')).map((chunk) =>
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
                  </p>
                </div>
              )
            }
            if (entry.role === 'tool') return null
            if (entry.role === 'marker') return null
            const batch = entry.calls ?? []
            return (
              <div key={entry.id} className="flex flex-col gap-(--inset-sm)">
                {entry.text && (
                  <ChatMessage
                    id={entry.id}
                    body={entry.text}
                    author={agent}
                    createdAt={entry.at}
                    resolveMention={resolveMention}
                  />
                )}
                {batch.length > 0 && <ToolActivity calls={batch} results={results} />}
              </div>
            )
          })}
          {stream && (
            <ChatMessage
              id="stream"
              body={stream}
              author={agent}
              streaming
              resolveMention={resolveMention}
            />
          )}
                    {question && (
            <QuestionCard
              question={textArg(question.args, 'question')}
              details={question.args}
              pending={answering}
              onAnswer={onAnswer}
            />
          )}
        </div>
      </div>
      <PendingInputs entries={session.pending_inputs.entries} />
      <Composer pending={sending} onSend={onSend} placeholder={t('session.placeholder')} />
    </section>
  )
}
