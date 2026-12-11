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
        `flex w-full items-center gap-2 rounded-lg p-2 text-left text-sm text-neutral-700 outline-none hover:bg-neutral-100 focus-visible:ring-2 focus-visible:ring-neutral-400/40 data-open:bg-neutral-100`,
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
        `w-(--anchor-width) rounded-lg border border-neutral-200 bg-white p-1 shadow-lg outline-none`,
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
        `flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-neutral-700 hover:bg-neutral-100`,
        className,
      )}
      {...props}
    />
  )
}
