import { useEffect, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemIndicator,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Textarea } from '@/components/ui/textarea'
import { ApiError, api } from '@/lib/api'
import { translateError } from '@/lib/errors'
import { useSession } from '@/lib/session'

type Agent = Awaited<ReturnType<typeof api.listAgents>>[number]
type SettingRow = Awaited<ReturnType<typeof api.listSettings>>[number]

type AgentDialogProps = {
  agent: Agent | null
  onClose: () => void
}

const NO_FALLBACK = '__none__'

function stringValue(rows: SettingRow[], key: string): string | null {
  const value = rows.find((row) => row.key === key)?.value
  return typeof value === 'string' ? value : null
}

export function AgentDialog({ agent, onClose }: AgentDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const authenticated = useSession((s) => s.authenticated)
  const [name, setName] = useState(agent?.name ?? '')
  const [mission, setMission] = useState(agent?.mission ?? '')
  const [keyId, setKeyId] = useState<string | null>(null)
  const [model, setModel] = useState<string | null>(null)
  const [fallbackModel, setFallbackModel] = useState<string | null>(null)
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const { data: providers } = useQuery({
    queryKey: ['providers'],
    queryFn: () => api.listProviders(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: secrets } = useQuery({
    queryKey: ['secrets'],
    queryFn: () => api.listSecrets(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: rows } = useQuery({
    queryKey: ['settings', agent?.id],
    queryFn: () => api.listSettings({ agent_id: agent?.id }),
    enabled: authenticated && agent !== null,
    gcTime: 0,
  })

  useEffect(() => {
    if (!rows) return
    setKeyId(stringValue(rows, 'agent.key'))
    setModel(stringValue(rows, 'agent.model'))
    setFallbackModel(stringValue(rows, 'agent.model.fallback'))
  }, [rows])

  const secret = (secrets ?? []).find((row) => row.id === keyId)
  const provider = (providers ?? []).find((row) => row.id === secret?.provider)
  const keyItems = (secrets ?? []).map((row) => ({
    value: row.id,
    label: `${row.name} (${row.provider})`,
  }))
  const modelItems = (provider?.models ?? []).map((id) => ({ value: id, label: id }))
  const fallbackItems = [{ value: NO_FALLBACK, label: t('agents.fallback.none') }, ...modelItems]
  const label = name.trim()

  const writeModelSettings = async (agentId: string) => {
    const existing = new Set((rows ?? []).map((row) => row.key))
    if (keyId !== null) {
      await api.putSetting('agent.key', { value: keyId, agent_id: agentId })
    } else if (existing.has('agent.key')) {
      await api.deleteSetting('agent.key', { agent_id: agentId })
    }
    if (keyId !== null && model !== null) {
      await api.putSetting('agent.model', { value: model, agent_id: agentId })
    } else if (existing.has('agent.model')) {
      await api.deleteSetting('agent.model', { agent_id: agentId })
    }
    if (keyId !== null && model !== null && fallbackModel !== null) {
      await api.putSetting('agent.model.fallback', { value: fallbackModel, agent_id: agentId })
    } else if (existing.has('agent.model.fallback')) {
      await api.deleteSetting('agent.model.fallback', { agent_id: agentId })
    }
  }

  const save = useMutation({
    mutationFn: async () => {
      const id = agent ? agent.id : (await api.createAgent({ name: label, mission })).id
      if (agent) await api.updateAgent(id, { name: label, mission })
      await writeModelSettings(id)
    },
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['agents'] })
      await queryClient.invalidateQueries({ queryKey: ['settings'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (label !== '' && !save.isPending) save.mutate()
  }

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogBackdrop />
      <DialogContent size="sm">
        <form className="flex flex-col gap-(--inset-lg) p-(--inset-lg)" onSubmit={onSubmit}>
          <DialogTitle>{agent ? t('agents.edit') : t('agents.new')}</DialogTitle>
          <Field name="name" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('agents.name')}</FieldLabel>
            <Input autoFocus value={name} onValueChange={setName} />
          </Field>
          <Field name="mission">
            <FieldLabel>{t('agents.mission')}</FieldLabel>
            <Textarea variant="default" rows={4} value={mission} onValueChange={setMission} />
          </Field>
          <Field name="key">
            <FieldLabel>{t('agents.key')}</FieldLabel>
            <Select
              items={keyItems}
              value={keyId}
              onValueChange={(value) => {
                setKeyId(value)
                setModel(null)
                setFallbackModel(null)
              }}
              placeholder={t('agents.key.placeholder')}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {keyItems.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                    <SelectItemIndicator />
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
          <Field name="model" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('agents.model')}</FieldLabel>
            <Select
              items={modelItems}
              value={model}
              onValueChange={setModel}
              placeholder={t('agents.model.placeholder')}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {modelItems.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                    <SelectItemIndicator />
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <FieldError>{errorCode ? translateError(errorCode) : ''}</FieldError>
          </Field>
          <Field name="fallback">
            <FieldLabel>{t('agents.fallback')}</FieldLabel>
            <Select
              items={fallbackItems}
              value={fallbackModel ?? NO_FALLBACK}
              onValueChange={(value) => setFallbackModel(value === NO_FALLBACK ? null : value)}
              placeholder={t('agents.fallback.none')}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {fallbackItems.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                    <SelectItemIndicator />
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
          <div className="flex justify-end gap-(--inset-md)">
            <Button type="button" variant="outline" onClick={onClose}>
              {t('channels.cancel')}
            </Button>
            <Button type="submit" disabled={label === '' || save.isPending}>
              {agent ? t('agents.save') : t('agents.create')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
