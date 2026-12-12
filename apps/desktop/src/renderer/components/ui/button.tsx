import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

type ButtonVariant = 'default' | 'ghost'
type ButtonSize = 'sm' | 'md' | 'icon'

type ButtonProps = Omit<ComponentProps<typeof UiButton>, 'className'> & {
  className?: string
  variant?: ButtonVariant
  size?: ButtonSize
}

const iconSize = `flex size-(--control-h-md) shrink-0 items-center justify-center`

const variants: Record<ButtonVariant, { base: string; sizes: Record<ButtonSize, string> }> = {
  default: {
    base: `flex items-center justify-center gap-1.5 rounded-control bg-neutral-900 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50`,
    sizes: {
      sm: `h-(--control-h-sm) px-2`,
      md: `h-(--control-h-md) px-3`,
      icon: iconSize,
    },
  },
  ghost: {
    base: `inline-flex items-center justify-center gap-1.5 rounded-control text-sm font-medium text-neutral-600 hover:bg-neutral-100`,
    sizes: {
      sm: `h-(--control-h-sm) px-2`,
      md: `h-(--control-h-md) px-3`,
      icon: iconSize,
    },
  },
}

export function Button({ className, variant = 'default', size = 'md', ...props }: ButtonProps) {
  const { base, sizes } = variants[variant]
  return <UiButton className={cn(base, sizes[size], className)} {...props} />
}
