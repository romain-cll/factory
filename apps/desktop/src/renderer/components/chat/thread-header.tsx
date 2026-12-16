import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'

type Props = {
  onClose: () => void
}

export function ThreadHeader({ onClose }: Props) {
  const { t } = useTranslation()

  return (
    <div className="flex shrink-0 items-center justify-between gap-2 px-(--inset-md) py-(--inset-sm)">
      <span className="truncate text-sm font-medium text-foreground">
        {t('channels.thread.title')}
      </span>
      <Button variant="ghost" size="sm" onClick={onClose} aria-label={t('channels.thread.close')}>
        <Icon icon={CloseIcon} />
      </Button>
    </div>
  )
}
