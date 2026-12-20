import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { AppearanceSettings } from '@/components/appearance-settings'
import { type SettingsCategory, SettingsDialogShell } from '@/components/settings-dialog-shell'
import { AccountIcon, AppearanceIcon, KeyIcon, ModelIcon } from '@/components/ui/icons'
import { TabsPanel } from '@/components/ui/tabs'

type AccountProfile = components['schemas']['AccountProfile']

type SettingsDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  account: AccountProfile
}

export function SettingsDialog({ open, onOpenChange, account }: SettingsDialogProps) {
  const { t } = useTranslation()
  const categories: [SettingsCategory, ...SettingsCategory[]] = [
    { value: 'account', label: t('settings.account'), icon: AccountIcon },
    { value: 'appearance', label: t('settings.appearance'), icon: AppearanceIcon },
    { value: 'keys', label: t('settings.keys'), icon: KeyIcon },
    { value: 'model', label: t('settings.model'), icon: ModelIcon },
  ]

  return (
    <SettingsDialogShell open={open} onOpenChange={onOpenChange} title={t('settings.title')} categories={categories}>
      <TabsPanel value="account">
        <dl className="flex flex-col gap-3">
          <div className="flex flex-col gap-0.5">
            <dt className="text-xs">{t('settings.account.email')}</dt>
            <dd>{account.email}</dd>
          </div>
          <div className="flex flex-col gap-0.5">
            <dt className="text-xs">{t('settings.account.username')}</dt>
            <dd>@{account.unique_username}</dd>
          </div>
        </dl>
      </TabsPanel>
      <TabsPanel value="appearance">
        <AppearanceSettings />
      </TabsPanel>
      <TabsPanel value="keys">
        <p>{t('settings.empty')}</p>
      </TabsPanel>
      <TabsPanel value="model">
        <p>{t('settings.empty')}</p>
      </TabsPanel>
    </SettingsDialogShell>
  )
}
