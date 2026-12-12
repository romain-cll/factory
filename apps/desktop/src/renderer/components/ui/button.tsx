import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

type ButtonProps = Omit<ComponentProps<typeof UiButton>, 'className'> & {
  className?: string
  variant?: 'default' | 'ghost'
}

const variants = {
  default: `w-full rounded-lg bg-neutral-900 px-4 py-2 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50`,
  ghost: `inline-flex w-auto items-center gap-1.5 rounded-md px-2 py-1 text-sm font-medium text-neutral-600 hover:bg-neutral-100`,
}

export function Button({ className, variant = 'default', ...props }: ButtonProps) {
  return <UiButton className={cn(variants[variant], className)} {...props} />
}
