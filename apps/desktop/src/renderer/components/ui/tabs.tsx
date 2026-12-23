import { type ComponentProps } from 'react'
import {
  Tabs as UiTabs,
  TabsList as UiTabsList,
  TabsPanel as UiTabsPanel,
  TabsTab as UiTabsTab,
} from '@ui-sdk/react/tabs'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Tabs(props: ClassNameProp<ComponentProps<typeof UiTabs>>) {
  return <UiTabs {...props} />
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
        `flex h-(--control-h-md) items-center gap-2 rounded-full px-2 text-left text-sm data-selected:font-medium`,
        className,
      )}
      {...props}
    />
  )
}

export function TabsPanel({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTabsPanel>>) {
  return <UiTabsPanel className={cn(`flex flex-col gap-4`, className)} {...props} />
}
