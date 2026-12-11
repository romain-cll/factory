import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'

export default function Model() {
  const { t } = useTranslation()
  const secrets = useQuery({ queryKey: ['secrets'], queryFn: () => api.listSecrets() })
  const [key, setKey] = useState('')
  const [model, setModel] = useState('')
  const [prompt, setPrompt] = useState('')
  const [error, setError] = useState<string | null>(null)

  const call = useMutation({
    mutationFn: () => api.callModel({ key, model: model || null, prompt }),
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  const res = call.data

  return (
    <div className="mx-auto max-w-2xl space-y-4 p-6">
      <h1 className="text-xl font-semibold">{t('model.title')}</h1>
      <div className="space-y-3">
        <div className="space-y-1">
          <Label htmlFor="model-key">{t('model.key')}</Label>
          <select
            id="model-key"
            className="w-full rounded-md border bg-background px-2 py-1"
            value={key}
            onChange={(e) => setKey(e.target.value)}
          >
            <option value="">{t('model.key')}</option>
            {(secrets.data ?? []).map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </div>
        <div className="space-y-1">
          <Label htmlFor="model-name">{t('model.model')}</Label>
          <input
            id="model-name"
            className="w-full rounded-md border bg-background px-2 py-1"
            value={model}
            onChange={(e) => setModel(e.target.value)}
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor="model-prompt">{t('model.prompt')}</Label>
          <Textarea id="model-prompt" value={prompt} onChange={(e) => setPrompt(e.target.value)} />
        </div>
        <Button disabled={call.isPending || !key || !prompt.trim()} onClick={() => call.mutate()}>
          {t('model.call')}
        </Button>
      </div>
      {error && <p className="text-sm text-destructive">{error}</p>}
      {res && (
        <div className="rounded-md border p-3">
          <div className="mb-1 text-sm font-medium">{t('model.answer')}</div>
          <p className="whitespace-pre-wrap text-sm">{res.content}</p>
          <div className="mt-2 text-xs text-muted-foreground">
            {t('model.usage')} {res.total_tokens} · {res.latency_ms} ms · {res.model}
          </div>
        </div>
      )}
    </div>
  )
}
