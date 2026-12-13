import { useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  AlertDialog,
  AlertDialogBackdrop,
  AlertDialogClose,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { ApiError, api } from '@/lib/api'
import { translateError } from '@/lib/errors'

type DeleteProviderKeyDialogProps = {
  id: string
  name: string
  onClose: () => void
}

export function DeleteProviderKeyDialog({ id, name, onClose }: DeleteProviderKeyDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const remove = useMutation({
    mutationFn: () => api.deleteSecret(id),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['secrets'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  return (
    <AlertDialog open onOpenChange={(next) => !next && !remove.isPending && onClose()}>
      <AlertDialogBackdrop />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('keys.delete.title', { name })}</AlertDialogTitle>
          <AlertDialogDescription>{t('keys.delete.description')}</AlertDialogDescription>
          {errorCode ? <p className="text-sm text-destructive">{translateError(errorCode)}</p> : null}
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogClose disabled={remove.isPending}>{t('channels.cancel')}</AlertDialogClose>
          <Button variant="destructive" disabled={remove.isPending} onClick={() => remove.mutate()}>
            {t('keys.delete')}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
