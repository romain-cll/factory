import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { AppearanceSettings } from '@/components/appearance-settings'
import { type SettingsGroup, SettingsDialogShell } from '@/components/settings-dialog-shell'
import { AccountIcon, AppearanceIcon, KeyIcon, ModelIcon } from '@/components/ui/icons'

type AccountProfile = components['schemas']['AccountProfile']

type SettingsDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  account: AccountProfile
}

export function SettingsDialog({ open, onOpenChange, account }: SettingsDialogProps) {
  const { t } = useTranslation()
  const groups: [SettingsGroup, ...SettingsGroup[]] = [
    {
      value: 'user',
      label: t('settings.title'),
      pages: [
        {
          value: 'account',
          label: t('settings.account'),
          icon: AccountIcon,
          content: (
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
          ),
        },
        {
          value: 'appearance',
          label: t('settings.appearance'),
          icon: AppearanceIcon,
          content: <AppearanceSettings />,
        },
        {
          value: 'keys',
          label: t('settings.keys'),
          icon: KeyIcon,
          content: <p>{t('settings.empty')}</p>,
        },
        {
          value: 'model',
          label: t('settings.model'),
          icon: ModelIcon,
          content: <p>{t('settings.empty')}</p>,
        },
      ],
    },
  ]

  return <SettingsDialogShell open={open} onOpenChange={onOpenChange} title={t('settings.title')} groups={groups} />
}
