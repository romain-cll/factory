import { type ComponentProps } from 'react'
import {
  Menu as UiMenu,
  MenuContent as UiMenuContent,
  MenuContextTrigger as UiMenuContextTrigger,
  MenuItem as UiMenuItem,
  MenuItemIcon as UiMenuItemIcon,
  MenuSeparator as UiMenuSeparator,
} from '@ui-sdk/react/menu'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Menu(props: ComponentProps<typeof UiMenu>) {
  return <UiMenu {...props} />
}

export function MenuContextTrigger({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiMenuContextTrigger>>) {
  return <UiMenuContextTrigger className={cn(`outline-none`, className)} {...props} />
}

export function MenuContent({ className, ...props }: ClassNameProp<ComponentProps<typeof UiMenuContent>>) {
  return (
    <UiMenuContent
      className={cn(
        `min-w-56 rounded-xl border border-border bg-popover p-(--inset-sm) text-popover-foreground shadow-lg outline-none`,
        className,
      )}
      {...props}
    />
  )
}

export function MenuItem({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiMenuItem>>) {
  return (
    <UiMenuItem
      className={cn(
        `flex cursor-pointer items-center gap-(--inset-sm) rounded-lg p-(--inset-sm) text-sm text-popover-foreground outline-none data-destructive:text-destructive data-highlighted:bg-foreground/10 data-destructive:data-highlighted:bg-destructive/10`,
        className,
      )}
      {...props}
    />
  )
}

export function MenuItemIcon({ className, ...props }: ClassNameProp<ComponentProps<typeof UiMenuItemIcon>>) {
  return <UiMenuItemIcon className={cn(`flex size-4 shrink-0 items-center justify-center`, className)} {...props} />
}

export function MenuSeparator({ className, ...props }: ClassNameProp<ComponentProps<typeof UiMenuSeparator>>) {
  return <UiMenuSeparator className={cn(`my-(--inset-sm) h-px bg-border`, className)} {...props} />
}
