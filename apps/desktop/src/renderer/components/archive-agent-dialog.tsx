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

type ArchiveAgentDialogProps = {
  id: string
  name: string
  onClose: () => void
}

export function ArchiveAgentDialog({ id, name, onClose }: ArchiveAgentDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const archive = useMutation({
    mutationFn: () => api.archiveAgent(id),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['agents'] })
      onClose()
    },
    onError: (error) => setErrorCode(error instanceof ApiError ? error.code : 'internal'),
  })

  return (
    <AlertDialog open onOpenChange={(next) => !next && !archive.isPending && onClose()}>
      <AlertDialogBackdrop />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('agents.archive.title', { name })}</AlertDialogTitle>
          <AlertDialogDescription>{t('agents.archive.description')}</AlertDialogDescription>
          {errorCode ? <p className="text-sm text-destructive">{translateError(errorCode)}</p> : null}
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogClose disabled={archive.isPending}>{t('channels.cancel')}</AlertDialogClose>
          <Button variant="destructive" disabled={archive.isPending} onClick={() => archive.mutate()}>
            {t('agents.archive')}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
