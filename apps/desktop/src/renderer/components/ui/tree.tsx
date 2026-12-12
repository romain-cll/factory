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

type LabelVariant = 'item' | 'section'
type GroupVariant = 'indent' | 'flat'

const labelBase = `flex min-w-0 items-center rounded-control px-2 select-none group-focus-visible/tree-item:ring-2 group-focus-visible/tree-item:ring-neutral-400/40`

const labelVariants: Record<LabelVariant, string> = {
  item: `h-(--control-h-sm) gap-1 text-sm text-neutral-600 hover:bg-neutral-100 hover:text-neutral-900 data-[current]:bg-neutral-200 data-[current]:font-medium data-[current]:text-neutral-900 data-[current]:hover:bg-neutral-200`,
  section: `group/section h-(--control-h-xs) gap-1 text-2xs leading-4 font-semibold tracking-wide text-neutral-400 uppercase`,
}

const groupVariants: Record<GroupVariant, string> = {
  indent: `pl-(--tree-indent)`,
  flat: '',
}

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

export function TreeItemLabel({
  className,
  variant = 'item',
  ...props
}: ClassNameProp<ComponentProps<typeof UiTreeItemLabel>> & { variant?: LabelVariant }) {
  return <UiTreeItemLabel className={cn(labelBase, labelVariants[variant], className)} {...props} />
}

export function TreeItemIndicator({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTreeItemIndicator>>) {
  return (
    <UiTreeItemIndicator
      className={cn(
        `flex shrink-0 items-center justify-center text-neutral-400 transition-transform duration-150 ease-out motion-reduce:transition-none data-[expanded]:rotate-90`,
        className,
      )}
      {...props}
    />
  )
}

export function TreeGroup({
  className,
  variant = 'indent',
  ...props
}: ClassNameProp<ComponentProps<typeof UiTreeGroup>> & { variant?: GroupVariant }) {
  return (
    <UiTreeGroup
      className={cn(
        `flex h-(--tree-group-height) flex-col gap-0.5 overflow-hidden transition-[height] duration-200 ease-out motion-reduce:transition-none`,
        groupVariants[variant],
        `[&:is([data-starting-style],[data-ending-style])]:h-0`,
        className,
      )}
      {...props}
    />
  )
}
