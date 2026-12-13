import { useTranslation } from 'react-i18next'
import type { components } from '@/api/schema'
import { Dialog, DialogBackdrop, DialogClose, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Tabs, TabsList, TabsPanel, TabsTab } from '@/components/ui/tabs'

type AccountProfile = components['schemas']['AccountProfile']

type SettingsDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  account: AccountProfile
}

export function SettingsDialog({ open, onOpenChange, account }: SettingsDialogProps) {
  const { t } = useTranslation()

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogBackdrop />
      <DialogContent>
        <DialogTitle className="sr-only">{t('settings.title')}</DialogTitle>
        <Tabs orientation="vertical" defaultValue="account" className="flex min-h-0 flex-1">
          <TabsList
            aria-label={t('settings.categories')}
            className="w-52 shrink-0 border-r border-border p-(--inset-lg)"
          >
            <TabsTab value="account">{t('settings.account')}</TabsTab>
            <TabsTab value="keys">{t('settings.keys')}</TabsTab>
            <TabsTab value="model">{t('settings.model')}</TabsTab>
          </TabsList>
          <div className="flex min-h-0 flex-1 flex-col overflow-y-auto p-(--inset-lg)">
            <TabsPanel value="account">
              <dl className="flex flex-col gap-3">
                <div className="flex flex-col gap-0.5">
                  <dt className="text-xs text-muted-foreground">{t('settings.account.email')}</dt>
                  <dd>{account.email}</dd>
                </div>
                <div className="flex flex-col gap-0.5">
                  <dt className="text-xs text-muted-foreground">{t('settings.account.username')}</dt>
                  <dd>@{account.unique_username}</dd>
                </div>
              </dl>
            </TabsPanel>
            <TabsPanel value="keys">
              <p className="text-muted-foreground">{t('settings.empty')}</p>
            </TabsPanel>
            <TabsPanel value="model">
              <p className="text-muted-foreground">{t('settings.empty')}</p>
            </TabsPanel>
          </div>
        </Tabs>
        <DialogClose aria-label={t('common.close')} className="absolute right-3 top-3">
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            aria-hidden="true"
            className="size-4"
          >
            <path d="M18 6 6 18" />
            <path d="m6 6 12 12" />
          </svg>
        </DialogClose>
      </DialogContent>
    </Dialog>
  )
}
