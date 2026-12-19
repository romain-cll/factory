import { useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { SendIcon } from '@/components/ui/icons'
import { Textarea } from '@/components/ui/textarea'

export const textArg = (args: unknown, key: string): string | null => {
  if (typeof args !== 'object' || args === null) return null
  const value = (args as Record<string, unknown>)[key]
  return typeof value === 'string' ? value : null
}

export type QuestionAnswer = {
  text: string
  by?: string | null
  at?: string | null
}

export const answerOf = (payload: unknown): QuestionAnswer | null => {
  if (typeof payload !== 'object' || payload === null) return null
  const answer = (payload as Record<string, unknown>).answer
  if (typeof answer !== 'object' || answer === null) return null
  const text = (answer as Record<string, unknown>).text
  if (typeof text !== 'string') return null
  const record = answer as Record<string, unknown>
  return {
    text,
    by: typeof record.by === 'string' ? record.by : null,
    at: typeof record.at === 'string' ? record.at : null,
  }
}

type Props = {
  question: string | null
  details?: unknown
  answer?: QuestionAnswer | null
  open?: boolean
  pending: boolean
  onAnswer: (text: string) => void
}

export function QuestionCard({
  question,
  details,
  answer = null,
  open = true,
  pending,
  onAnswer,
}: Props) {
  const { t } = useTranslation()
  const [draft, setDraft] = useState('')
  const body = draft.trim()

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!body || pending) return
    onAnswer(body)
    setDraft('')
  }

  return (
    <form
      onSubmit={submit}
      className="mx-(--inset-md) flex flex-col gap-2 rounded-md border border-border bg-muted p-(--inset-md)"
    >
      <span className="text-2xs font-medium tracking-wide text-faint-foreground uppercase">
        {t('session.question.title')}
      </span>
      {question ? (
        <p className="text-sm break-words whitespace-pre-wrap text-foreground">{question}</p>
      ) : (
        <pre className="max-h-24 overflow-auto text-2xs break-words whitespace-pre-wrap text-foreground">
          {JSON.stringify(details, null, 2)}
        </pre>
      )}
      {answer ? (
        <div className="flex flex-col gap-1 border-t border-border pt-(--inset-sm)">
          <span className="text-2xs font-medium tracking-wide text-faint-foreground uppercase">
            {t('session.question.answered')}
          </span>
          <p className="text-sm break-words whitespace-pre-wrap text-foreground">{answer.text}</p>
        </div>
      ) : (
        open && (
          <>
            <Textarea
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              placeholder={t('session.question.placeholder')}
              aria-label={t('session.question.placeholder')}
              variant="default"
            />
            <Button type="submit" size="sm" disabled={!body || pending} className="self-end">
              <Icon icon={SendIcon} />
              {t('session.question.answer')}
            </Button>
          </>
        )
      )}
    </form>
  )
}
