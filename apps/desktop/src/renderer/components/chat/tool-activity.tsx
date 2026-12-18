import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import {
  Accordion,
  AccordionHeader,
  AccordionItem,
  AccordionPanel,
  AccordionTrigger,
} from '@/components/ui/accordion'
import { SessionStatusDot } from '@/components/chat/session-status'
import { cn } from '@/lib/utils'

type Call = components['schemas']['ToolCall']
type Entry = components['schemas']['Entry']
type Result = Extract<Entry, { role: 'tool' }>

type Props = {
  calls: Call[]
  results: Map<string, Result>
}

export function ToolActivity({ calls, results }: Props) {
  const { t } = useTranslation()

  return (
    <Accordion className="mx-(--inset-md)">
      <AccordionItem value="calls">
        <AccordionHeader>
          <AccordionTrigger>
            <SessionStatusDot status={results.size < calls.length ? 'running' : 'done'} />
            {t('session.tools.used', { count: calls.length })}
          </AccordionTrigger>
        </AccordionHeader>
        <AccordionPanel>
          <ul className="flex flex-col gap-(--inset-sm)">
            {calls.map((call) => (
              <CallRow key={call.id} call={call} result={results.get(call.id)} />
            ))}
          </ul>
        </AccordionPanel>
      </AccordionItem>
    </Accordion>
  )
}

function CallRow({ call, result }: { call: Call; result?: Result }) {
  const { t } = useTranslation()

  return (
    <li className="rounded-md border border-border p-(--inset-sm)">
      <div className="flex items-center gap-2">
        <span className="min-w-0 truncate text-2xs font-medium text-foreground">{call.name}</span>
        <span
          className={cn(
            `ml-auto shrink-0 text-2xs`,
            result ? (result.is_error ? `text-destructive` : `text-faint-foreground`) : `text-faint-foreground`,
          )}
        >
          {result ? (result.is_error ? t('session.tools.failed') : t('session.tools.done')) : t('session.tools.running')}
        </span>
      </div>
      <pre className="mt-1 max-h-24 overflow-auto text-2xs break-words whitespace-pre-wrap text-faint-foreground">
        {JSON.stringify(call.args, null, 2)}
      </pre>
      {result && (
        <pre className="mt-1 max-h-48 overflow-auto text-2xs break-words whitespace-pre-wrap text-foreground">
          {result.content}
        </pre>
      )}
    </li>
  )
}
