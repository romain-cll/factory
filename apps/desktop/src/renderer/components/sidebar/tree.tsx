import { type ComponentProps } from 'react'
import {
  Tree,
  TreeGroup,
  TreeItem,
  TreeItemIndicator,
  TreeItemLabel,
} from '@/components/ui/tree'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }
type LabelVariant = 'item' | 'section'

const labelVariants: Record<LabelVariant, string> = {
  item: `text-sm text-(--ui-muted-foreground) hover:bg-(--ui-sidebar-item-background-hover) hover:text-(--ui-primary) data-[current]:bg-(--ui-muted) data-[current]:font-medium data-[current]:text-(--ui-primary) data-[current]:hover:bg-(--ui-muted)`,
  section: `text-xs group/section font-normal text-(--ui-sidebar-foreground) hover:bg-(--ui-sidebar-item-background-hover) hover:text-(--ui-primary) has-[button]:pr-(--inset-sm)`,
}

export function SidebarTree({ className, ...props }: ClassNameProp<ComponentProps<typeof Tree>>) {
  return <Tree className={cn(`w-full max-w-none gap-(--inset-xl)`, className)} {...props} />
}

export function SidebarTreeItem({ className, ...props }: ClassNameProp<ComponentProps<typeof TreeItem>>) {
  return <TreeItem className={cn(`group/row gap-0`, className)} {...props} />
}

export function SidebarTreeItemLabel({
  className,
  variant = 'item',
  ...props
}: ClassNameProp<ComponentProps<typeof TreeItemLabel>> & { variant?: LabelVariant }) {
  return (
    <TreeItemLabel
      className={cn(`h-(--control-h-sm) w-full gap-2 rounded-(--ui-sidebar-radius) px-(--inset-md)`, labelVariants[variant], className)}
      {...props}
    />
  )
}

export function SidebarTreeItemIndicator({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof TreeItemIndicator>>) {
  return (
    <TreeItemIndicator
      className={cn(
        `rotate-0 text-(--ui-muted-foreground) transition-transform duration-150 ease-out motion-reduce:transition-none data-[expanded]:rotate-90`,
        className,
      )}
      {...props}
    />
  )
}

export function SidebarTreeGroup({ className, ...props }: ClassNameProp<ComponentProps<typeof TreeGroup>>) {
  return <TreeGroup className={cn(`mt-0 gap-0`, className)} {...props} />
}

export function SidebarTreeSection({ className, ...props }: ClassNameProp<ComponentProps<'div'>>) {
  return <div role="group" className={cn(`flex flex-col gap-0`, className)} {...props} />
}
