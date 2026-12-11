import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

export function Button({
  className,
  ...props
}: Omit<ComponentProps<typeof UiButton>, 'className'> & { className?: string }) {
  return (
    <UiButton
      className={cn(
        `w-full rounded-lg bg-neutral-900 px-4 py-2 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50`,
        className,
      )}
      {...props}
    />
  )
}
