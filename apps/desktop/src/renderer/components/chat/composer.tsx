import { useRef, useState, type FormEvent, type KeyboardEvent, type UIEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { AddIcon, SendIcon } from '@/components/ui/icons'
import { Textarea } from '@/components/ui/textarea'
import {
  type TriggerMenuDataItem,
  TriggerMenu,
  TriggerMenuContent,
  TriggerMenuEmpty,
  TriggerMenuInput,
  TriggerMenuItem,
  TriggerMenuList,
  TriggerMenuStatus,
} from '@/components/ui/trigger-menu'
import { api } from '@/lib/api'
import { encodeMentions, type MentionName, splitDraftMentions } from '@/lib/mentions'

type Props = {
  pending: boolean
  onSend: (body: string) => void
}

const MENTION_LIMIT = 5

export function Composer({ pending, onSend }: Props) {
  const { t } = useTranslation()
  const [body, setBody] = useState('')
  const [menuOpen, setMenuOpen] = useState(false)
  const field = useRef<HTMLTextAreaElement | null>(null)
  const overlay = useRef<HTMLDivElement | null>(null)
  const mentioned = useRef<Map<string, string>>(new Map())

  const searchAgents = async (
    query: string,
    { signal }: { signal: AbortSignal },
  ): Promise<TriggerMenuDataItem[]> => {
    const agents = await api.listAgents({ q: query, limit: MENTION_LIMIT, signal })
    for (const agent of agents) mentioned.current.set(agent.id, agent.name)
    return agents.map((agent) => ({ value: agent.id, label: agent.name }))
  }

  const names = (): MentionName[] =>
    [...mentioned.current].map(([id, name]) => ({ id, name }))

  const syncScroll = (event: UIEvent<HTMLTextAreaElement>) => {
    const mirror = overlay.current
    if (mirror) mirror.scrollTop = event.currentTarget.scrollTop
  }

  const draft = splitDraftMentions(body, names())

  const send = () => {
    const text = body.trim()
    if (!text) return
    onSend(encodeMentions(text, names()))
    setBody('')
  }

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault()
    send()
  }

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== 'Enter') return
    if (menuOpen) return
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
      className="mx-auto w-full max-w-3xl rounded-2xl border border-border bg-popover p-(--inset-xl) shadow-sm"
    >
      <TriggerMenu
        open={menuOpen}
        onOpenChange={(open) => setMenuOpen(open)}
        triggers={[{ char: '@', items: searchAgents, maxVisible: MENTION_LIMIT }]}
      >
        <div className="relative flex flex-col">
          <div
            ref={overlay}
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 overflow-hidden text-sm break-words whitespace-pre-wrap text-transparent"
          >
            {draft.map((chunk) =>
              chunk.mention ? (
                <span key={chunk.key} className="rounded-sm bg-foreground/10">
                  {chunk.text}
                </span>
              ) : (
                <span key={chunk.key}>{chunk.text}</span>
              ),
            )}
          </div>
          <TriggerMenuInput
            render={
              <Textarea
                ref={field}
                autoResize
                value={body}
                onValueChange={setBody}
                onKeyDown={handleKeyDown}
                onScroll={syncScroll}
                placeholder={t('channels.placeholder')}
                aria-label={t('channels.placeholder')}
                className="relative max-h-40 min-h-(--control-h-xl)"
              />
            }
          />
        </div>
        <TriggerMenuStatus />
        <TriggerMenuContent side="top" align="start" sideOffset={6}>
          <TriggerMenuEmpty>{t('channels.mentions.empty')}</TriggerMenuEmpty>
          <TriggerMenuList>
            {(state) =>
              (state.items as TriggerMenuDataItem[]).map((item) => (
                <TriggerMenuItem key={item.value} value={item.value} label={item.label}>
                  {item.label}
                </TriggerMenuItem>
              ))
            }
          </TriggerMenuList>
        </TriggerMenuContent>
      </TriggerMenu>
      <div className="flex items-center justify-between">
        <Button type="button" variant="ghost" size="md" aria-label={t('channels.attach')}>
          <Icon icon={AddIcon} />
        </Button>
        <Button type="submit" size="md" disabled={!body.trim() || pending} aria-label={t('channels.send')}>
          <Icon icon={SendIcon} />
        </Button>
      </div>
    </form>
  )
}
