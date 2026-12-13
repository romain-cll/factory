import { type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Dialog, DialogBackdrop, DialogClose, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Icon, type IconData } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'
import { Tabs, TabsList, TabsTab } from '@/components/ui/tabs'

export type SettingsCategory = {
  value: string
  label: string
  icon: IconData
}

type SettingsDialogShellProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  categories: [SettingsCategory, ...SettingsCategory[]]
  children: ReactNode
}

export function SettingsDialogShell({ open, onOpenChange, title, categories, children }: SettingsDialogShellProps) {
  const { t } = useTranslation()
  const [first] = categories

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogBackdrop />
      <DialogContent>
        <DialogTitle className="sr-only">{title}</DialogTitle>
        <Tabs orientation="vertical" defaultValue={first.value} className="flex min-h-0 flex-1">
          <TabsList aria-label={t('settings.categories')} className="w-52 shrink-0 border-r border-border p-(--inset-md)">
            {categories.map((category) => (
              <TabsTab key={category.value} value={category.value}>
                <Icon icon={category.icon} className="text-faint-foreground" />
                {category.label}
              </TabsTab>
            ))}
          </TabsList>
          <div className="flex min-h-0 flex-1 flex-col overflow-y-auto p-(--inset-lg)">{children}</div>
        </Tabs>
        <DialogClose aria-label={t('common.close')} className="absolute right-3 top-3">
          <Icon icon={CloseIcon} />
        </DialogClose>
      </DialogContent>
    </Dialog>
  )
}
