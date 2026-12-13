import { useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemIndicator,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { ApiError, api } from '@/lib/api'
import { translateError } from '@/lib/errors'
import { useSession } from '@/lib/session'

type SecretMeta = Awaited<ReturnType<typeof api.listSecrets>>[number]

type ProviderKeyDialogProps = {
  secret: SecretMeta | null
  onClose: () => void
}

export function ProviderKeyDialog({ secret, onClose }: ProviderKeyDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const authenticated = useSession((s) => s.authenticated)
  const [name, setName] = useState(secret?.name ?? '')
  const [value, setValue] = useState('')
  const [provider, setProvider] = useState(secret?.provider ?? '')
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const { data: providers } = useQuery({
    queryKey: ['providers'],
    queryFn: () => api.listProviders(),
    enabled: authenticated,
    gcTime: 0,
  })

  const items = (providers ?? []).map((info) => ({ value: info.id, label: info.name }))
  const providerId = provider === '' ? (items[0]?.value ?? '') : provider
  const label = name.trim()
  const save = useMutation({
    mutationFn: () => api.createSecret({ name: label, value, provider: providerId }),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['secrets'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (label !== '' && value !== '' && providerId !== '' && !save.isPending) save.mutate()
  }

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogBackdrop />
      <DialogContent size="sm">
        <form className="flex flex-col gap-(--inset-lg) p-(--inset-lg)" onSubmit={onSubmit}>
          <DialogTitle>
            {secret ? t('keys.update.title', { name: secret.name }) : t('keys.add.title')}
          </DialogTitle>
          <Field name="name" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('keys.name')}</FieldLabel>
            <Input
              autoFocus
              readOnly={secret !== null}
              value={name}
              onValueChange={setName}
              className="border-input read-only:text-muted-foreground focus-visible:ring-ring/40"
            />
          </Field>
          <Field name="provider">
            <FieldLabel>{t('keys.provider')}</FieldLabel>
            <Select
              items={items}
              value={providerId}
              onValueChange={(next) => setProvider(next ?? '')}
              placeholder={t('keys.provider')}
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
          <Field name="value" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('keys.value')}</FieldLabel>
            <Input
              type="password"
              autoComplete="off"
              value={value}
              onValueChange={setValue}
              className="border-input focus-visible:ring-ring/40"
            />
            {secret ? <FieldDescription>{t('keys.value.replace')}</FieldDescription> : null}
            <FieldError>{errorCode ? translateError(errorCode) : ''}</FieldError>
          </Field>
          <div className="flex justify-end gap-(--inset-md)">
            <Button type="button" variant="outline" onClick={onClose}>
              {t('channels.cancel')}
            </Button>
            <Button type="submit" disabled={label === '' || value === '' || providerId === '' || save.isPending}>
              {t('keys.create')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
