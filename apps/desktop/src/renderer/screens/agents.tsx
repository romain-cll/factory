import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { AgentDialog } from '@/components/agent-dialog'
import { ArchiveAgentDialog } from '@/components/archive-agent-dialog'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { AddIcon, AgentsIcon, DeleteIcon, EditIcon } from '@/components/ui/icons'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

type Agent = Awaited<ReturnType<typeof api.listAgents>>[number]

export default function Agents() {
  const { t, i18n } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const [editing, setEditing] = useState<Agent | 'new' | null>(null)
  const [archiving, setArchiving] = useState<Agent | null>(null)
  const { data: agents } = useQuery({
    queryKey: ['agents'],
    queryFn: () => api.listAgents(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: settings } = useQuery({
    queryKey: ['settings'],
    queryFn: () => api.listSettings(),
    enabled: authenticated,
    gcTime: 0,
  })

  const modelOf = (agentId: string, key: string) => {
    const value = settings?.find((row) => row.agent_id === agentId && row.key === key)?.value
    return typeof value === 'string' ? value : null
  }

  const createdAt = (date: string) =>
    new Intl.DateTimeFormat(i18n.language, { dateStyle: 'short' }).format(new Date(date))

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-(--inset-lg) px-(--inset-md) pt-(--inset-md)">
      <div className="flex items-center justify-between gap-(--inset-md)">
        <h1 className="text-base font-semibold">{t('agents.title')}</h1>
        <Button size="md" onClick={() => setEditing('new')}>
          <Icon icon={AddIcon} />
          {t('agents.create')}
        </Button>
      </div>
      {!agents || agents.length === 0 ? (
        <p className="text-sm">{t('agents.empty')}</p>
      ) : (
        <ul className="flex min-h-0 flex-1 flex-col gap-(--inset-sm) overflow-y-auto">
          {agents.map((agent) => (
            <li
              key={agent.id}
              className="flex flex-col gap-(--inset-sm) rounded-xl border p-(--inset-md)"
            >
              <div className="flex items-center gap-(--inset-sm)">
                <Icon icon={AgentsIcon} />
                <span className="truncate text-sm font-medium">{agent.name}</span>
                <time
                  dateTime={agent.created_at}
                  className="ml-auto shrink-0 text-xs"
                >
                  {createdAt(agent.created_at)}
                </time>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  aria-label={t('agents.edit')}
                  onClick={() => setEditing(agent)}
                >
                  <Icon icon={EditIcon} />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  aria-label={t('agents.archive')}
                  onClick={() => setArchiving(agent)}
                >
                  <Icon icon={DeleteIcon} />
                </Button>
              </div>
              {agent.mission === '' ? null : (
                <p className="text-sm break-words whitespace-pre-wrap">
                  {agent.mission}
                </p>
              )}
              <dl className="flex flex-wrap gap-(--inset-md) text-xs">
                <div className="flex gap-1">
                  <dt>{t('agents.model')}</dt>
                  <dd>{modelOf(agent.id, 'agent.model') ?? t('agents.model.unset')}</dd>
                </div>
                <div className="flex gap-1">
                  <dt>{t('agents.fallback')}</dt>
                  <dd>{modelOf(agent.id, 'agent.model.fallback') ?? t('agents.model.unset')}</dd>
                </div>
              </dl>
            </li>
          ))}
        </ul>
      )}
      {editing && (
        <AgentDialog agent={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />
      )}
      {archiving && (
        <ArchiveAgentDialog
          id={archiving.id}
          name={archiving.name}
          onClose={() => setArchiving(null)}
        />
      )}
    </div>
  )
}
