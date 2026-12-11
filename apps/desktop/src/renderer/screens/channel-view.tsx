import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useParams } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Separator } from '@/components/ui/separator'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'

export default function ChannelView() {
  const { t } = useTranslation()
  const { channelId } = useParams({ from: '/_layout/channels/$channelId' })
  const qc = useQueryClient()
  const channels = useQuery({ queryKey: ['channels'], queryFn: () => api.listChannels() })
  const messages = useQuery({
    queryKey: ['messages', channelId],
    queryFn: () => api.listMessages(channelId),
  })
  const [body, setBody] = useState('')
  const [replyTo, setReplyTo] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const channel = channels.data?.find((c) => c.id === channelId)

  const post = useMutation({
    mutationFn: () => api.postMessage(channelId, { body, thread_root_id: replyTo }),
    onSuccess: () => {
      setBody('')
      setReplyTo(null)
      setError(null)
      void qc.invalidateQueries({ queryKey: ['messages', channelId] })
    },
    onError: (e) => setError(e instanceof ApiError ? translateError(e.code) : translateError('internal')),
  })

  return (
    <div className="flex h-full flex-col">
      <div className="border-b p-3">
        <h1 className="text-lg font-semibold">{`# ${channel?.name ?? channelId}`}</h1>
      </div>
      <div className="flex-1 space-y-3 overflow-auto p-4">
        {(messages.data ?? []).length === 0 && <p className="text-sm text-muted-foreground">{t('channels.empty')}</p>}
        {(messages.data ?? []).map((m) => (
          <div key={m.id}>
            <div className="flex items-center gap-2">
              <span className="text-sm font-medium">{m.actor_agent_id ? t('agents.title') : t('channels.human')}</span>
              <span className="text-xs text-muted-foreground">{m.created_at}</span>
              {m.run_id && <Badge variant="secondary">{t('agents.runs')}</Badge>}
            </div>
            <p className="whitespace-pre-wrap text-sm">{m.body}</p>
            <button className="text-xs text-muted-foreground hover:underline" onClick={() => setReplyTo(m.id)}>
              {t('channels.reply')}
            </button>
            <Separator className="mt-2" />
          </div>
        ))}
      </div>
      <div className="space-y-2 border-t p-3">
        {replyTo && (
          <div className="text-xs text-muted-foreground">
            {t('channels.reply')} ·{' '}
            <button className="underline" onClick={() => setReplyTo(null)}>
              {t('channels.cancel')}
            </button>
          </div>
        )}
        <div className="flex gap-2">
          <Input
            value={body}
            placeholder={t('channels.placeholder')}
            onChange={(e) => setBody(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void post.mutate()
            }}
          />
          <Button disabled={post.isPending || !body.trim()} onClick={() => post.mutate()}>
            {t('channels.send')}
          </Button>
        </div>
        {error && <p className="text-sm text-destructive">{error}</p>}
      </div>
    </div>
  )
}
