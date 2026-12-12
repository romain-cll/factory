import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

type ButtonVariant = 'default' | 'ghost' | 'outline' | 'subtle'
type ButtonSize = 'xs' | 'sm' | 'md' | 'icon'

type ButtonProps = Omit<ComponentProps<typeof UiButton>, 'className'> & {
  className?: string
  variant?: ButtonVariant
  size?: ButtonSize
}

const base = `flex shrink-0 items-center justify-center gap-1.5 text-sm font-medium`

const variants: Record<ButtonVariant, string> = {
  default: `bg-neutral-900 text-white hover:bg-neutral-700 data-disabled:opacity-50`,
  ghost: `text-neutral-600 hover:bg-neutral-100`,
  outline: `border border-neutral-900 bg-transparent text-neutral-900 hover:bg-neutral-100`,
  subtle: `text-current hover:bg-neutral-100`,
}

const sizes: Record<ButtonSize, string> = {
  xs: `size-(--control-h-2xs) rounded-xs`,
  sm: `h-(--control-h-sm) rounded-sm px-2`,
  md: `h-(--control-h-md) rounded-md px-3`,
  icon: `size-(--control-h-md) rounded-md`,
}

export function Button({ className, variant = 'default', size = 'md', ...props }: ButtonProps) {
  return <UiButton className={cn(base, variants[variant], sizes[size], className)} {...props} />
}
