import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { SidebarIcon } from '@/components/ui/icons'
import { useSidebar } from './provider'

export function SidebarToggle() {
  const { t } = useTranslation()
  const { toggle } = useSidebar()

  return (
    <Button variant="ghost" size="icon-md" aria-label={t('app.sidebar.toggle')} onClick={toggle}>
      <Icon icon={SidebarIcon} />
    </Button>
  )
}
