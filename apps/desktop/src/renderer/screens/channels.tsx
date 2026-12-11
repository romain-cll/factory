import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'

export default function ChannelsIndex() {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const channels = useQuery({ queryKey: ['channels'], queryFn: () => api.listChannels() })
  const [kind, setKind] = useState('channel')
  const [parentId, setParentId] = useState('')
  const [name, setName] = useState('')
  const [error, setError] = useState<string | null>(null)

  const create = useMutation({
    mutationFn: () =>
      api.createChannel({
        kind,
        parent_id: kind === 'channel' && parentId ? parentId : null,
        name: name || null,
        is_private: false,
      }),
    onSuccess: () => {
      setName('')
      setError(null)
      void qc.invalidateQueries({ queryKey: ['channels'] })
    },
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  return (
    <div className="mx-auto max-w-md p-6">
      <h1 className="mb-4 text-xl font-semibold">{t('channels.new')}</h1>
      <div className="space-y-3">
        <div className="space-y-1">
          <Label htmlFor="kind">{t('channels.kind')}</Label>
          <select id="kind" className="w-full rounded-md border bg-background px-2 py-1" value={kind} onChange={(e) => setKind(e.target.value)}>
            <option value="category">{t('channels.kind.category')}</option>
            <option value="channel">{t('channels.kind.channel')}</option>
          </select>
        </div>
        {kind === 'channel' && (
          <div className="space-y-1">
            <Label htmlFor="parent">{t('channels.parent')}</Label>
            <select id="parent" className="w-full rounded-md border bg-background px-2 py-1" value={parentId} onChange={(e) => setParentId(e.target.value)}>
              <option value="">{t('channels.none')}</option>
              {(channels.data ?? [])
                .filter((c) => c.kind === 'category')
                .map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name ?? c.id}
                  </option>
                ))}
            </select>
          </div>
        )}
        <div className="space-y-1">
          <Label htmlFor="name">{t('channels.name')}</Label>
          <Input id="name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <Button disabled={create.isPending} onClick={() => create.mutate()}>
          {t('channels.create')}
        </Button>
        {error && <p className="text-sm text-destructive">{error}</p>}
      </div>
    </div>
  )
}
