import { type ComponentProps } from 'react'
import {
  Popover as UiPopover,
  PopoverClose as UiPopoverClose,
  PopoverContent as UiPopoverContent,
  PopoverTitle as UiPopoverTitle,
  PopoverTrigger as UiPopoverTrigger,
} from '@ui-sdk/react/popover'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Popover(props: ComponentProps<typeof UiPopover>) {
  return <UiPopover {...props} />
}

export function PopoverTrigger({ className, ...props }: ClassNameProp<ComponentProps<typeof UiPopoverTrigger>>) {
  return (
    <UiPopoverTrigger
      className={cn(
        `flex h-(--button-h-md) w-full items-center gap-2 rounded-full px-3 text-left text-sm`,
        className,
      )}
      {...props}
    />
  )
}

export function PopoverContent({ className, ...props }: ClassNameProp<ComponentProps<typeof UiPopoverContent>>) {
  return (
    <UiPopoverContent
      className={cn(
        `w-(--anchor-width) rounded-lg border p-(--inset-sm)`,
        className,
      )}
      {...props}
    />
  )
}

export function PopoverTitle({ className, ...props }: ClassNameProp<ComponentProps<typeof UiPopoverTitle>>) {
  return <UiPopoverTitle className={cn(`text-sm font-medium`, className)} {...props} />
}

export function PopoverClose({ className, ...props }: ClassNameProp<ComponentProps<typeof UiPopoverClose>>) {
  return (
    <UiPopoverClose
      className={cn(
        `flex h-(--button-h-md) w-full items-center gap-2 rounded-md px-3 text-left text-sm`,
        className,
      )}
      {...props}
    />
  )
}
