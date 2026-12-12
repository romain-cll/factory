import { useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'

type Props = {
  pending: boolean
  onSend: (body: string) => void
}

export function Composer({ pending, onSend }: Props) {
  const { t } = useTranslation()
  const [body, setBody] = useState('')
  const field = useRef<HTMLTextAreaElement | null>(null)

  const send = () => {
    const text = body.trim()
    if (!text) return
    onSend(text)
    setBody('')
  }

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault()
    send()
  }

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== 'Enter') return
    event.preventDefault()
    if (event.metaKey || event.ctrlKey) {
      const element = field.current
      const start = element?.selectionStart ?? body.length
      const end = element?.selectionEnd ?? body.length
      setBody(`${body.slice(0, start)}\n${body.slice(end)}`)
      requestAnimationFrame(() => element?.setSelectionRange(start + 1, start + 1))
      return
    }
    send()
  }

  return (
    <form
      onSubmit={handleSubmit}
      className="mx-auto w-full max-w-3xl rounded-overlay border border-neutral-200 bg-white p-(--inset-md) shadow-sm"
    >
      <Textarea
        ref={field}
        autoResize
        value={body}
        onValueChange={setBody}
        onKeyDown={handleKeyDown}
        placeholder={t('channels.placeholder')}
        aria-label={t('channels.placeholder')}
        className="max-h-40 min-h-(--control-h-xl)"
      />
      <div className="flex items-center justify-between">
        <Button type="button" variant="ghost" size="icon" aria-label={t('channels.attach')}>
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            aria-hidden="true"
            className="size-4"
          >
            <path d="M12 5v14" />
            <path d="M5 12h14" />
          </svg>
        </Button>
        <Button type="submit" size="icon" disabled={!body.trim() || pending} aria-label={t('channels.send')}>
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            aria-hidden="true"
            className="size-4"
          >
            <path d="M12 19V5" />
            <path d="m5 12 7-7 7 7" />
          </svg>
        </Button>
      </div>
    </form>
  )
}
