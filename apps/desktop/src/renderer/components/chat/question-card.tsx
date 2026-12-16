import { useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { SendIcon } from '@/components/ui/icons'
import { Textarea } from '@/components/ui/textarea'

type Call = components['schemas']['ToolCall']

const textArg = (args: unknown, key: string): string | null => {
  if (typeof args !== 'object' || args === null) return null
  const value = (args as Record<string, unknown>)[key]
  return typeof value === 'string' ? value : null
}

type Props = {
  call: Call
  pending: boolean
  onAnswer: (text: string) => void
}

export function QuestionCard({ call, pending, onAnswer }: Props) {
  const { t } = useTranslation()
  const [answer, setAnswer] = useState('')
  const question = textArg(call.args, 'question')
  const body = answer.trim()

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!body || pending) return
    onAnswer(body)
    setAnswer('')
  }

  return (
    <form
      onSubmit={submit}
      className="mx-(--inset-md) flex flex-col gap-2 rounded-lg border border-border bg-muted p-(--inset-md)"
    >
      <span className="text-2xs font-medium tracking-wide text-faint-foreground uppercase">
        {t('session.question.title')}
      </span>
      {question ? (
        <p className="text-sm break-words whitespace-pre-wrap text-foreground">{question}</p>
      ) : (
        <pre className="max-h-24 overflow-auto text-2xs break-words whitespace-pre-wrap text-foreground">
          {JSON.stringify(call.args, null, 2)}
        </pre>
      )}
      <Textarea
        value={answer}
        onChange={(event) => setAnswer(event.target.value)}
        placeholder={t('session.question.placeholder')}
        aria-label={t('session.question.placeholder')}
        variant="default"
      />
      <Button type="submit" size="sm" disabled={!body || pending} className="self-end">
        <Icon icon={SendIcon} />
        {t('session.question.answer')}
      </Button>
    </form>
  )
}
