import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { DeleteProviderKeyDialog } from '@/components/delete-provider-key-dialog'
import { ProviderKeyDialog } from '@/components/provider-key-dialog'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { AddIcon, DeleteIcon, EditIcon } from '@/components/ui/icons'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

type SecretMeta = Awaited<ReturnType<typeof api.listSecrets>>[number]

export function AiProviders() {
  const { t, i18n } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const [editing, setEditing] = useState<SecretMeta | 'new' | null>(null)
  const [removal, setRemoval] = useState<SecretMeta | null>(null)
  const { data: secrets } = useQuery({
    queryKey: ['secrets'],
    queryFn: () => api.listSecrets(),
    enabled: authenticated,
    gcTime: 0,
  })
  const { data: providers } = useQuery({
    queryKey: ['providers'],
    queryFn: () => api.listProviders(),
    enabled: authenticated,
    gcTime: 0,
  })

  if (!secrets) return null

  const providerName = (id: string) => providers?.find((provider) => provider.id === id)?.name ?? id
  const updatedAt = (date: string) =>
    new Intl.DateTimeFormat(i18n.language, { dateStyle: 'short', timeStyle: 'short' }).format(new Date(date))

  return (
    <div className="flex flex-col gap-(--inset-lg)">
      <div className="flex items-center justify-between gap-(--inset-md)">
        <p className="min-w-0 text-sm text-muted-foreground">{t('keys.description')}</p>
        <Button size="md" onClick={() => setEditing('new')}>
          <Icon icon={AddIcon} />
          {t('keys.add')}
        </Button>
      </div>
      {secrets.length === 0 ? (
        <p className="text-sm text-faint-foreground">{t('keys.empty')}</p>
      ) : (
        <ul className="flex flex-col gap-(--inset-sm)">
          {secrets.map((secret) => (
            <li
              key={secret.id}
              className="flex items-center gap-(--inset-sm) rounded-md border border-border p-(--inset-md)"
            >
              <div className="flex min-w-0 flex-1 flex-col">
                <span className="truncate text-sm font-medium text-foreground">{secret.name}</span>
                <span className="truncate text-xs text-faint-foreground">
                  {providerName(secret.provider)} · {t('keys.updated')}{' '}
                  <time dateTime={secret.updated_at}>{updatedAt(secret.updated_at)}</time>
                </span>
              </div>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={t('keys.update')}
                onClick={() => setEditing(secret)}
              >
                <Icon icon={EditIcon} />
              </Button>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={t('keys.delete')}
                onClick={() => setRemoval(secret)}
              >
                <Icon icon={DeleteIcon} />
              </Button>
            </li>
          ))}
        </ul>
      )}
      {editing && (
        <ProviderKeyDialog secret={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />
      )}
      {removal && (
        <DeleteProviderKeyDialog id={removal.id} name={removal.name} onClose={() => setRemoval(null)} />
      )}
    </div>
  )
}
