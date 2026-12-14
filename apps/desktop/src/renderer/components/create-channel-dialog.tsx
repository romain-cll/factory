import { useState, type FormEvent } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { ApiError, api } from '@/lib/api'
import { translateError } from '@/lib/errors'

type Created = { id: string; kind: string; parent_id?: string | null }

type CreateChannelDialogProps = {
  kind: 'category' | 'channel'
  parentId: string | null
  onClose: () => void
  onCreated?: (created: Created) => void
}

export function CreateChannelDialog({ kind, parentId, onClose, onCreated }: CreateChannelDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [name, setName] = useState('')
  const [errorCode, setErrorCode] = useState<string | null>(null)

  const create = useMutation({
    mutationFn: (channelName: string) => api.createChannel({ kind, parent_id: parentId, name: channelName }),
    onSuccess: async (created) => {
      onCreated?.(created)
      await queryClient.invalidateQueries({ queryKey: ['channels'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  const channelName = name.trim()
  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (channelName !== '' && !create.isPending) create.mutate(channelName)
  }

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogBackdrop />
      <DialogContent size="sm">
        <form className="flex flex-col gap-(--inset-lg) p-(--inset-lg)" onSubmit={onSubmit}>
          <DialogTitle>{t(kind === 'category' ? 'channels.new.category' : 'channels.new')}</DialogTitle>
          <Field name="name" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('channels.name')}</FieldLabel>
            <Input
              autoFocus
              value={name}
              onValueChange={setName}
              className="border-input focus-visible:ring-ring/40"
            />
            <FieldError>{errorCode ? translateError(errorCode) : ''}</FieldError>
          </Field>
          <div className="flex justify-end gap-(--inset-md)">
            <Button type="button" variant="outline" onClick={onClose}>
              {t('channels.cancel')}
            </Button>
            <Button type="submit" disabled={channelName === '' || create.isPending}>
              {t('channels.create')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
