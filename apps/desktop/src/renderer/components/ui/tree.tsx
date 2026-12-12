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
type LabelSize = 'xs' | 'sm' | 'md'
type GroupVariant = 'indent' | 'flat'

const labelBase = `flex min-w-0 items-center select-none group-focus-visible/tree-item:ring-2 group-focus-visible/tree-item:ring-neutral-400/40`

const labelSizes: Record<LabelSize, string> = {
  xs: `h-(--control-h-xs) rounded-sm pl-2`,
  sm: `h-(--control-h-sm) rounded-sm pl-2`,
  md: `h-(--control-h-md) rounded-md pl-3`,
}

const labelVariants: Record<LabelVariant, string> = {
  item: `gap-1 pr-2 text-sm text-neutral-600 hover:bg-neutral-900/10 hover:text-neutral-900 data-[current]:bg-neutral-900/15 data-[current]:font-medium data-[current]:text-neutral-900 data-[current]:hover:bg-neutral-900/20`,
  section: `group/section gap-1 pr-1 text-xs leading-4 text-neutral-400 hover:bg-neutral-900/10`,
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
  size = 'sm',
  ...props
}: ClassNameProp<ComponentProps<typeof UiTreeItemLabel>> & {
  variant?: LabelVariant
  size?: LabelSize
}) {
  return (
    <UiTreeItemLabel
      className={cn(labelBase, labelSizes[size], labelVariants[variant], className)}
      {...props}
    />
  )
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
