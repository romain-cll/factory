import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useNavigate, useRouterState } from '@tanstack/react-router'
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
import { api } from '@/lib/api'

type DeleteChannelDialogProps = {
  id: string
  kind: 'category' | 'channel'
  name: string
  onClose: () => void
}

export function DeleteChannelDialog({ id, kind, name, onClose }: DeleteChannelDialogProps) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const pathname = useRouterState({ select: (state) => state.location.pathname })

  const remove = useMutation({
    mutationFn: () => api.deleteChannel(id),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['channels'] })
      onClose()
      if (pathname === `/channels/${id}`) await navigate({ to: '/' })
    },
  })

  return (
    <AlertDialog open onOpenChange={(next) => !next && !remove.isPending && onClose()}>
      <AlertDialogBackdrop />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>
            {t(kind === 'category' ? 'channels.delete.category.title' : 'channels.delete.channel.title', {
              name,
            })}
          </AlertDialogTitle>
          <AlertDialogDescription>
            {t(
              kind === 'category'
                ? 'channels.delete.category.description'
                : 'channels.delete.channel.description',
            )}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogClose disabled={remove.isPending}>{t('channels.cancel')}</AlertDialogClose>
          <Button variant="destructive" disabled={remove.isPending} onClick={() => remove.mutate()}>
            {t('channels.delete.confirm')}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
