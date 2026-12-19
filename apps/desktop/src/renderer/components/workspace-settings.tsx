import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { SettingsIcon } from '@/components/ui/icons'
import { WorkspaceSettingsDialog } from '@/components/workspace-settings-dialog'

export function WorkspaceSettings() {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)

  return (
    <>
      <Button variant="ghost" size="icon-md" aria-label={t('app.workspaceSettings')} onClick={() => setOpen(true)}>
        <Icon icon={SettingsIcon} />
      </Button>
      <WorkspaceSettingsDialog open={open} onOpenChange={setOpen} />
    </>
  )
}
