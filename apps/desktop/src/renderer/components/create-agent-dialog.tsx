import { useState, type FormEvent } from 'react'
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

type CreateAgentDialogProps = {
  onClose: () => void
}

export function CreateAgentDialog({ onClose }: CreateAgentDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const authenticated = useSession((s) => s.authenticated)
  const [name, setName] = useState('')
  const [mission, setMission] = useState('')
  const [model, setModel] = useState<string | null>(null)
  const [fallbackModel, setFallbackModel] = useState<string | null>(null)
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const { data: providers } = useQuery({
    queryKey: ['providers'],
    queryFn: () => api.listProviders(),
    enabled: authenticated,
    gcTime: 0,
  })

  const items = [...new Set((providers ?? []).flatMap((provider) => provider.models))]
    .sort()
    .map((id) => ({ value: id, label: id }))
  const label = name.trim()
  const create = useMutation({
    mutationFn: () =>
      api.createAgent({ name: label, mission, model, fallback_model: fallbackModel }),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['agents'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (label !== '' && !create.isPending) create.mutate()
  }

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogBackdrop />
      <DialogContent size="sm">
        <form className="flex flex-col gap-(--inset-lg) p-(--inset-lg)" onSubmit={onSubmit}>
          <DialogTitle>{t('agents.new')}</DialogTitle>
          <Field name="name" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('agents.name')}</FieldLabel>
            <Input
              autoFocus
              value={name}
              onValueChange={setName}
              className="border-input focus-visible:ring-ring/40"
            />
          </Field>
          <Field name="mission">
            <FieldLabel>{t('agents.mission')}</FieldLabel>
            <Textarea
              variant="default"
              rows={4}
              value={mission}
              onValueChange={setMission}
            />
          </Field>
          <Field name="model">
            <FieldLabel>{t('agents.model')}</FieldLabel>
            <Select
              items={items}
              value={model}
              onValueChange={setModel}
              placeholder={t('agents.model.auto')}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {items.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                    <SelectItemIndicator />
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
          <Field name="fallback" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('agents.fallback')}</FieldLabel>
            <Select
              items={items}
              value={fallbackModel}
              onValueChange={setFallbackModel}
              placeholder={t('agents.model.auto')}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {items.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                    <SelectItemIndicator />
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <FieldError>{errorCode ? translateError(errorCode) : ''}</FieldError>
          </Field>
          <div className="flex justify-end gap-(--inset-md)">
            <Button type="button" variant="outline" onClick={onClose}>
              {t('channels.cancel')}
            </Button>
            <Button type="submit" disabled={label === '' || create.isPending}>
              {t('agents.create')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
