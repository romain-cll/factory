import { useState, type FormEvent } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { ApiError, api } from '@/lib/api'
import { translateError } from '@/lib/errors'

type RenameChannelDialogProps = {
  id: string
  kind: 'category' | 'channel'
  name: string
  onClose: () => void
}

export function RenameChannelDialog({ id, kind, name, onClose }: RenameChannelDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [value, setValue] = useState(name)
  const [errorCode, setErrorCode] = useState<string | null>(null)

  const rename = useMutation({
    mutationFn: (nextName: string) => api.renameChannel(id, { name: nextName }),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['channels'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  const nextName = value.trim()
  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (nextName !== '' && nextName !== name && !rename.isPending) rename.mutate(nextName)
  }

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogBackdrop />
      <DialogContent size="sm">
        <form className="flex flex-col gap-(--inset-lg) p-(--inset-lg)" onSubmit={onSubmit}>
          <DialogTitle>
            {t(kind === 'category' ? 'channels.rename.category' : 'channels.rename.channel')}
          </DialogTitle>
          <Field name="name" invalid={errorCode !== null || undefined}>
            <FieldLabel>{t('channels.name')}</FieldLabel>
            <Input
              autoFocus
              value={value}
              onValueChange={setValue}
              className="border-input focus-visible:ring-ring/40"
            />
            <FieldError>{errorCode ? translateError(errorCode) : ''}</FieldError>
          </Field>
          <div className="flex justify-end gap-(--inset-md)">
            <Button type="button" variant="outline" onClick={onClose}>
              {t('channels.cancel')}
            </Button>
            <Button type="submit" disabled={nextName === '' || nextName === name || rename.isPending}>
              {t('channels.rename.submit')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
