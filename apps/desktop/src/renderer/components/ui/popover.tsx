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
        `flex h-(--button-h-md) w-full items-center gap-2 rounded-md px-3 text-left text-sm text-foreground outline-none hover:bg-foreground/10 focus-visible:ring-2 focus-visible:ring-ring/40 data-open:bg-foreground/10`,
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
        `w-(--anchor-width) rounded-lg border border-border bg-popover p-(--inset-sm) shadow-lg outline-none`,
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
        `flex h-(--button-h-md) w-full items-center gap-2 rounded-md px-3 text-left text-sm text-foreground hover:bg-foreground/10`,
        className,
      )}
      {...props}
    />
  )
}
