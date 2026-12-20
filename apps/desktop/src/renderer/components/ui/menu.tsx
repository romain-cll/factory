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

export function MenuContextTrigger(props: ClassNameProp<ComponentProps<typeof UiMenuContextTrigger>>) {
  return <UiMenuContextTrigger {...props} />
}

export function MenuContent({ className, ...props }: ClassNameProp<ComponentProps<typeof UiMenuContent>>) {
  return (
    <UiMenuContent
      className={cn(
        `min-w-56 rounded-lg border p-(--inset-sm)`,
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
        `flex h-(--button-h-md) cursor-pointer items-center gap-2 rounded-md px-3 text-sm`,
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
  return <UiMenuSeparator className={cn(`my-(--inset-sm) h-px`, className)} {...props} />
}
