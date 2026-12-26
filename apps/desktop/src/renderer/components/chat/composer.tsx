import { useState, type FormEvent, type KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { AddIcon, SendIcon } from '@/components/ui/icons'
import {
  createTokenInputController,
  TokenInput,
  TokenInputEditor,
  TokenInputToken,
  type TokenInputValue,
} from '@/components/ui/token-input'
import {
  type TriggerMenuDataItem,
  TriggerMenu,
  TriggerMenuContent,
  TriggerMenuEmpty,
  TriggerMenuItem,
  TriggerMenuList,
  TriggerMenuStatus,
} from '@/components/ui/trigger-menu'
import { api } from '@/lib/api'

type Props = {
  pending: boolean
  onSend: (body: string) => void
  placeholder?: string
}

const MENTION_LIMIT = 5

const toBody = (value: TokenInputValue): string =>
  value.map((part) => (typeof part === 'string' ? part : `<@${part.value}>`)).join('')

export function Composer({ pending, onSend, placeholder }: Props) {
  const { t } = useTranslation()
  const hint = placeholder ?? t('channels.placeholder')
  const [draft, setDraft] = useState<TokenInputValue>([])
  const [controller] = useState(createTokenInputController)
  const body = toBody(draft).trim()

  const searchAgents = async (
    query: string,
    { signal }: { signal: AbortSignal },
  ): Promise<TriggerMenuDataItem[]> => {
    const agents = await api.listAgents({ q: query, limit: MENTION_LIMIT, signal })
    return agents.map((agent) => ({ value: agent.id, label: agent.name }))
  }

  const send = () => {
    if (!body || pending) return
    onSend(body)
    setDraft([])
  }

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault()
    send()
  }

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== 'Enter' || !event.metaKey) return
    event.preventDefault()
    controller.insert('\n')
  }

  return (
    <form
      onSubmit={handleSubmit}
      className="mx-(--inset-md) mb-(--inset-md) flex flex-col gap-(--inset-sm) rounded-xl border bg-(--ui-control-background) p-(--inset-sm) shadow-(--ui-shadow)"
    >
      <TokenInput
        value={draft}
        onValueChange={setDraft}
        onSubmit={send}
        controller={controller}
        renderToken={(token) => <TokenInputToken>@{token.label}</TokenInputToken>}
      >
        <TokenInputEditor
          className="composer-input border-0 bg-(--ui-control-background)"
          placeholder={hint}
          aria-label={hint}
          onKeyDown={handleKeyDown}
        />
        <TriggerMenu triggers={[{ char: '@', items: searchAgents, maxVisible: MENTION_LIMIT }]}>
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
      </TokenInput>
      <div className="flex items-center justify-between">
        <Button type="button" variant="outline" size="icon-md" aria-label={t('channels.attach')}>
          <Icon icon={AddIcon} />
        </Button>
        <Button type="submit" size="icon-md" disabled={!body || pending} aria-label={t('channels.send')}>
          <Icon icon={SendIcon} />
        </Button>
      </div>
    </form>
  )
}
