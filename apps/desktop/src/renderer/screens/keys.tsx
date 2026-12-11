import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'

export default function Keys() {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const secrets = useQuery({ queryKey: ['secrets'], queryFn: () => api.listSecrets() })
  const providers = useQuery({ queryKey: ['providers'], queryFn: () => api.listProviders() })
  const [name, setName] = useState('')
  const [value, setValue] = useState('')
  const [provider, setProvider] = useState('')
  const [error, setError] = useState<string | null>(null)

  const create = useMutation({
    mutationFn: () => api.createSecret({ name, value, provider }),
    onSuccess: () => {
      setName('')
      setValue('')
      setProvider('')
      setError(null)
      void qc.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  const remove = useMutation({
    mutationFn: (id: string) => api.deleteSecret(id),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  return (
    <div className="space-y-6 p-6">
      <h1 className="text-xl font-semibold">{t('keys.title')}</h1>
      <div className="max-w-md space-y-3">
        <div className="space-y-1">
          <Label htmlFor="secret-name">{t('keys.name')}</Label>
          <Input id="secret-name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label htmlFor="secret-value">{t('keys.value')}</Label>
          <Input id="secret-value" type="password" value={value} onChange={(e) => setValue(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label htmlFor="secret-provider">{t('keys.provider')}</Label>
          <select
            id="secret-provider"
            className="w-full rounded-md border bg-background px-2 py-1"
            value={provider}
            onChange={(e) => setProvider(e.target.value)}
          >
            <option value="">{t('keys.provider')}</option>
            {(providers.data ?? []).map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </div>
        <Button disabled={create.isPending || !name.trim() || !value || !provider} onClick={() => create.mutate()}>
          {t('keys.create')}
        </Button>
      </div>
      <div className="space-y-2">
        {(secrets.data ?? []).length === 0 && <p className="text-sm text-muted-foreground">{t('keys.empty')}</p>}
        {(secrets.data ?? []).map((s) => (
          <div key={s.id} className="flex items-center justify-between rounded-md border p-3">
            <div>
              <div className="font-medium">{s.name}</div>
              <div className="text-xs text-muted-foreground">
                {s.provider} · {t('keys.updated')} {s.updated_at}
              </div>
            </div>
            <Button variant="destructive" size="sm" disabled={remove.isPending} onClick={() => remove.mutate(s.id)}>
              {t('keys.delete')}
            </Button>
          </div>
        ))}
      </div>
      {error && <p className="text-sm text-destructive">{error}</p>}
    </div>
  )
}
