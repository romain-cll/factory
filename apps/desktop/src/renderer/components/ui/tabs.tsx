import { type ComponentProps } from 'react'
import {
  Tabs as UiTabs,
  TabsList as UiTabsList,
  TabsPanel as UiTabsPanel,
  TabsTab as UiTabsTab,
} from '@ui-sdk/react/tabs'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Tabs({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTabs>>) {
  return <UiTabs className={cn(`outline-none`, className)} {...props} />
}

export function TabsList({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTabsList>>) {
  return (
    <UiTabsList
      className={cn(`flex items-stretch gap-1 data-[orientation=vertical]:flex-col`, className)}
      {...props}
    />
  )
}

export function TabsTab({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTabsTab>>) {
  return (
    <UiTabsTab
      className={cn(
        `flex h-(--control-h-md) items-center gap-2 rounded-control px-2 text-left text-sm text-neutral-600 outline-none hover:bg-neutral-100 focus-visible:ring-2 focus-visible:ring-neutral-400/40 data-selected:bg-neutral-100 data-selected:font-medium data-selected:text-neutral-900`,
        className,
      )}
      {...props}
    />
  )
}

export function TabsPanel({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTabsPanel>>) {
  return <UiTabsPanel className={cn(`flex flex-col gap-4 outline-none`, className)} {...props} />
}
