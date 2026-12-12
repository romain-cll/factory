import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

type ButtonVariant = 'default' | 'ghost' | 'outline'
type ButtonSize = 'xs' | 'sm' | 'md'

type ButtonProps = Omit<ComponentProps<typeof UiButton>, 'className'> & {
  className?: string
  variant?: ButtonVariant
  size?: ButtonSize
}

const base = `flex shrink-0 items-center justify-center gap-1.5 text-sm font-medium`

const variants: Record<ButtonVariant, string> = {
  default: `bg-neutral-900 text-white hover:bg-neutral-900/80 data-disabled:opacity-50`,
  ghost: `text-neutral-900 hover:bg-neutral-900/10`,
  outline: `border border-neutral-900 bg-transparent text-neutral-900 hover:bg-neutral-900/10`,
}

const sizes: Record<ButtonSize, string> = {
  xs: `rounded-sm p-1`,
  sm: `rounded-sm p-2`,
  md: `rounded-md p-3`,
}

export function Button({ className, variant = 'default', size = 'md', ...props }: ButtonProps) {
  return <UiButton className={cn(base, variants[variant], sizes[size], className)} {...props} />
}
