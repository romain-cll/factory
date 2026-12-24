import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import {
  SidebarTree,
  SidebarTreeItem,
  SidebarTreeItemLabel,
  SidebarTreeSection,
} from '@/components/sidebar/tree'
import { Dialog, DialogBackdrop, DialogClose, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Icon, type IconData } from '@/components/ui/icon'
import { CloseIcon } from '@/components/ui/icons'

export type SettingsPage = {
  value: string
  label: string
  icon: IconData
  content: ReactNode
}

export type SettingsGroup = {
  value: string
  label: string
  pages: [SettingsPage, ...SettingsPage[]]
}

type SettingsDialogShellProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  groups: [SettingsGroup, ...SettingsGroup[]]
}

export function SettingsDialogShell({ open, onOpenChange, title, groups }: SettingsDialogShellProps) {
  const { t } = useTranslation()
  const [firstGroup] = groups
  const [firstPage] = firstGroup.pages
  const [value, setValue] = useState(firstPage.value)
  const pages = groups.flatMap((group) => group.pages)
  const pageValues = new Set(pages.map((page) => page.value))
  const current = pages.find((page) => page.value === value) ?? firstPage
  const items = pages.map((page) => ({ value: page.value, label: page.label }))

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogBackdrop />
      <DialogContent>
        <DialogTitle className="sr-only">{title}</DialogTitle>
        <div className="flex min-h-0 flex-1">
          <aside className="w-52 shrink-0 overflow-y-auto border-r bg-(--ui-sidebar-background) p-(--inset-md) text-(--ui-sidebar-foreground)">
            <SidebarTree
              aria-label={t('settings.categories')}
              items={items}
              mode="none"
              current={value}
              onAction={(next) => {
                if (pageValues.has(next)) setValue(next)
              }}
            >
              {groups.map((group) => (
                <SidebarTreeSection key={group.value} aria-label={group.label}>
                  <div
                    aria-hidden="true"
                    className="flex h-(--control-h-sm) items-center px-(--inset-md) text-xs font-normal text-(--ui-sidebar-foreground)"
                  >
                    <span className="truncate">{group.label}</span>
                  </div>
                  {group.pages.map((page) => (
                    <SidebarTreeItem key={page.value} value={page.value}>
                      <SidebarTreeItemLabel>
                        <Icon icon={page.icon} size="xs" />
                        <span className="truncate">{page.label}</span>
                      </SidebarTreeItemLabel>
                    </SidebarTreeItem>
                  ))}
                </SidebarTreeSection>
              ))}
            </SidebarTree>
          </aside>
          <div className="flex min-h-0 flex-1 flex-col">
            <div className="flex items-center justify-between gap-(--inset-md) p-(--inset-md)">
              <p className="min-w-0 truncate text-base font-semibold">{current.label}</p>
              <DialogClose aria-label={t('common.close')}>
                <Icon icon={CloseIcon} />
              </DialogClose>
            </div>
            <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-(--inset-md) pb-(--inset-md)">
              {current.content}
            </div>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
