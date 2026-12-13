import { useState, type ReactNode } from 'react'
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
  const [value, setValue] = useState(first.value)
  const current = categories.find((category) => category.value === value) ?? first

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogBackdrop />
      <DialogContent>
        <DialogTitle className="sr-only">{title}</DialogTitle>
        <Tabs
          orientation="vertical"
          value={value}
          onValueChange={(next) => next && setValue(next)}
          className="flex min-h-0 flex-1"
        >
          <TabsList aria-label={t('settings.categories')} className="w-52 shrink-0 border-r border-border p-(--inset-md)">
            {categories.map((category) => (
              <TabsTab key={category.value} value={category.value}>
                <Icon icon={category.icon} className="text-faint-foreground" />
                {category.label}
              </TabsTab>
            ))}
          </TabsList>
          <div className="flex min-h-0 flex-1 flex-col">
            <div className="flex items-center justify-between gap-(--inset-md) px-(--inset-lg) pt-(--inset-lg) pb-(--inset-xl)">
              <p className="min-w-0 truncate text-base font-semibold text-foreground">{current.label}</p>
              <DialogClose aria-label={t('common.close')}>
                <Icon icon={CloseIcon} />
              </DialogClose>
            </div>
            <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-(--inset-lg) pb-(--inset-lg)">{children}</div>
          </div>
        </Tabs>
      </DialogContent>
    </Dialog>
  )
}
