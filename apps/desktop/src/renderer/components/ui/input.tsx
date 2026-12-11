import { type ComponentProps } from 'react'
import { Input as UiInput } from '@ui-sdk/react/input'
import { cn } from '@/lib/utils'

export function Input({
  className,
  ...props
}: Omit<ComponentProps<typeof UiInput>, 'className'> & { className?: string }) {
  return (
    <UiInput
      className={cn(
        `w-full rounded-lg border bg-white px-3 py-2 text-sm outline-none focus-visible:ring-2`,
        className,
      )}
      {...props}
    />
  )
}
