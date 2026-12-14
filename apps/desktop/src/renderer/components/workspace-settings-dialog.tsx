import { useTranslation } from 'react-i18next'
import { AiProviders } from '@/components/ai-providers'
import { type SettingsCategory, SettingsDialogShell } from '@/components/settings-dialog-shell'
import { AgentsIcon, AiProvidersIcon, RolesIcon } from '@/components/ui/icons'
import { TabsPanel } from '@/components/ui/tabs'

type WorkspaceSettingsDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function WorkspaceSettingsDialog({ open, onOpenChange }: WorkspaceSettingsDialogProps) {
  const { t } = useTranslation()
  const categories: [SettingsCategory, ...SettingsCategory[]] = [
    { value: 'providers', label: t('workspace.settings.providers'), icon: AiProvidersIcon },
    { value: 'agents', label: t('workspace.settings.agents'), icon: AgentsIcon },
    { value: 'roles', label: t('workspace.settings.roles'), icon: RolesIcon },
  ]

  return (
    <SettingsDialogShell
      open={open}
      onOpenChange={onOpenChange}
      title={t('workspace.settings.title')}
      categories={categories}
    >
      <TabsPanel value="providers">
        <AiProviders />
      </TabsPanel>
      <TabsPanel value="agents">
        <p className="text-muted-foreground">{t('settings.empty')}</p>
      </TabsPanel>
      <TabsPanel value="roles">
        <p className="text-muted-foreground">{t('settings.empty')}</p>
      </TabsPanel>
    </SettingsDialogShell>
  )
}
