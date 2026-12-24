import { useTranslation } from 'react-i18next'
import { AiProviders } from '@/components/ai-providers'
import { type SettingsGroup, SettingsDialogShell } from '@/components/settings-dialog-shell'
import { AgentsIcon, AiProvidersIcon, RolesIcon } from '@/components/ui/icons'

type WorkspaceSettingsDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function WorkspaceSettingsDialog({ open, onOpenChange }: WorkspaceSettingsDialogProps) {
  const { t } = useTranslation()
  const groups: [SettingsGroup, ...SettingsGroup[]] = [
    {
      value: 'workspace',
      label: t('workspace.settings.title'),
      pages: [
        {
          value: 'providers',
          label: t('workspace.settings.providers'),
          icon: AiProvidersIcon,
          content: <AiProviders />,
        },
        {
          value: 'agents',
          label: t('workspace.settings.agents'),
          icon: AgentsIcon,
          content: <p>{t('settings.empty')}</p>,
        },
        {
          value: 'roles',
          label: t('workspace.settings.roles'),
          icon: RolesIcon,
          content: <p>{t('settings.empty')}</p>,
        },
      ],
    },
  ]

  return (
    <SettingsDialogShell
      open={open}
      onOpenChange={onOpenChange}
      title={t('workspace.settings.title')}
      groups={groups}
    />
  )
}
