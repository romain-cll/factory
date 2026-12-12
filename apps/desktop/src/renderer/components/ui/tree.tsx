import { type ComponentProps } from 'react'
import {
  Tree as UiTree,
  TreeGroup as UiTreeGroup,
  TreeItem as UiTreeItem,
  TreeItemIndicator as UiTreeItemIndicator,
  TreeItemLabel as UiTreeItemLabel,
} from '@ui-sdk/react/tree'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Tree({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTree>>) {
  return <UiTree className={cn(`flex flex-col gap-0.5 outline-none`, className)} {...props} />
}

export function TreeItem({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTreeItem>>) {
  return (
    <UiTreeItem
      className={cn(`group/tree-item flex flex-col gap-0.5 outline-none`, className)}
      {...props}
    />
  )
}

export function TreeItemLabel({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTreeItemLabel>>) {
  return (
    <UiTreeItemLabel
      className={cn(
        `flex min-w-0 items-center gap-1.5 rounded-md px-2 py-1 text-sm text-neutral-600 select-none hover:bg-neutral-100 data-[current]:bg-neutral-100 data-[current]:font-medium data-[current]:text-neutral-900`,
        `group-focus-visible/tree-item:ring-2 group-focus-visible/tree-item:ring-neutral-400/40`,
        className,
      )}
      {...props}
    />
  )
}

export function TreeItemIndicator({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTreeItemIndicator>>) {
  return (
    <UiTreeItemIndicator
      className={cn(
        `flex size-4 shrink-0 items-center justify-center text-neutral-400 transition-transform duration-150 ease-out motion-reduce:transition-none data-[expanded]:rotate-90`,
        className,
      )}
      {...props}
    />
  )
}

export function TreeGroup({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTreeGroup>>) {
  return (
    <UiTreeGroup
      className={cn(
        `flex h-(--tree-group-height) flex-col gap-0.5 overflow-hidden pl-5.5 transition-[height] duration-200 ease-out motion-reduce:transition-none`,
        `[&:is([data-starting-style],[data-ending-style])]:h-0`,
        className,
      )}
      {...props}
    />
  )
}
