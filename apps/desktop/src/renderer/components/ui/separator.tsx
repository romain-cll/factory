import { type ComponentProps } from 'react'
import { Separator as UiSeparator } from '@ui-sdk/react/separator'
import { cn } from '@/lib/utils'

export function Separator({ className, ...props }: Omit<ComponentProps<typeof UiSeparator>, 'className'> & { className?: string }) {
  return (
    <UiSeparator
      className={cn(
        `shrink-0 bg-neutral-200 data-[orientation=horizontal]:h-px data-[orientation=horizontal]:w-full data-[orientation=vertical]:h-full data-[orientation=vertical]:w-px`,
        className,
      )}
      {...props}
    />
  )
}
