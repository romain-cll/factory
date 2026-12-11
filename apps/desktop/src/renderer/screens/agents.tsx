import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'

export default function Agents() {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const agents = useQuery({ queryKey: ['agents'], queryFn: () => api.listAgents() })
  const runs = useQuery({ queryKey: ['runs'], queryFn: () => api.listRuns() })
  const secrets = useQuery({ queryKey: ['secrets'], queryFn: () => api.listSecrets() })
  const [name, setName] = useState('')
  const [mission, setMission] = useState('')
  const [runAgentId, setRunAgentId] = useState<string | null>(null)
  const [runKey, setRunKey] = useState('')
  const [runInput, setRunInput] = useState('')
  const [answer, setAnswer] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const create = useMutation({
    mutationFn: () => api.createAgent({ name, mission, model: null, fallback_model: null }),
    onSuccess: () => {
      setName('')
      setMission('')
      setError(null)
      void qc.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  const run = useMutation({
    mutationFn: () => api.createRun(runAgentId as string, { key: runKey, input: runInput }),
    onSuccess: (res) => {
      setAnswer(res.answer ?? null)
      setRunInput('')
      setError(null)
      void qc.invalidateQueries({ queryKey: ['runs'] })
    },
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  return (
    <div className="space-y-6 p-6">
      <h1 className="text-xl font-semibold">{t('agents.title')}</h1>
      <div className="max-w-md space-y-3">
        <div className="space-y-1">
          <Label htmlFor="agent-name">{t('agents.name')}</Label>
          <Input id="agent-name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label htmlFor="agent-mission">{t('agents.mission')}</Label>
          <Textarea id="agent-mission" value={mission} onChange={(e) => setMission(e.target.value)} />
        </div>
        <Button disabled={create.isPending || !name.trim()} onClick={() => create.mutate()}>
          {t('agents.create')}
        </Button>
      </div>
      <div className="space-y-3">
        {(agents.data ?? []).length === 0 && <p className="text-sm text-muted-foreground">{t('agents.empty')}</p>}
        {(agents.data ?? []).map((a) => (
          <div key={a.id} className="rounded-md border p-3">
            <div className="flex items-center gap-2">
              <span className="font-medium">{a.name}</span>
              <Badge variant="secondary">{a.status}</Badge>
            </div>
            <p className="mt-1 text-sm text-muted-foreground">{a.mission}</p>
            {runAgentId === a.id ? (
              <div className="mt-2 space-y-2">
                <select
                  className="w-full rounded-md border bg-background px-2 py-1"
                  value={runKey}
                  onChange={(e) => setRunKey(e.target.value)}
                >
                  <option value="">{t('agents.key')}</option>
                  {(secrets.data ?? []).map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name}
                    </option>
                  ))}
                </select>
                <Input value={runInput} placeholder={t('agents.input')} onChange={(e) => setRunInput(e.target.value)} />
                <div className="flex gap-2">
                  <Button disabled={run.isPending || !runKey || !runInput.trim()} onClick={() => run.mutate()}>
                    {t('agents.run')}
                  </Button>
                  <Button variant="outline" onClick={() => setRunAgentId(null)}>
                    {t('channels.cancel')}
                  </Button>
                </div>
              </div>
            ) : (
              <Button variant="outline" className="mt-2" onClick={() => setRunAgentId(a.id)}>
                {t('agents.run')}
              </Button>
            )}
          </div>
        ))}
      </div>
      {answer && (
        <div className="rounded-md border p-3">
          <div className="mb-1 text-sm font-medium">{t('agents.answer')}</div>
          <p className="whitespace-pre-wrap text-sm">{answer}</p>
        </div>
      )}
      <div>
        <h2 className="mb-2 text-lg font-medium">{t('agents.runs')}</h2>
        {(runs.data ?? []).map((r) => (
          <div key={r.id} className="flex items-center gap-2 border-b py-1 text-sm">
            <Badge variant={r.status === 'done' ? 'default' : 'secondary'}>{r.status}</Badge>
            <span className="text-muted-foreground">{r.created_at}</span>
          </div>
        ))}
      </div>
      {error && <p className="text-sm text-destructive">{error}</p>}
    </div>
  )
}
