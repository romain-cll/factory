import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

type ButtonVariant = 'default' | 'ghost'
type ButtonSize = 'default' | 'icon'

type ButtonProps = Omit<ComponentProps<typeof UiButton>, 'className'> & {
  className?: string
  variant?: ButtonVariant
  size?: ButtonSize
}

const variants: Record<ButtonVariant, { base: string; sizes: Record<ButtonSize, string> }> = {
  default: {
    base: `flex items-center justify-center rounded-lg bg-neutral-900 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50`,
    sizes: {
      default: `w-full px-4 py-2`,
      icon: `aspect-square p-2`,
    },
  },
  ghost: {
    base: `inline-flex items-center justify-center gap-1.5 rounded-md text-sm font-medium text-neutral-600 hover:bg-neutral-100`,
    sizes: {
      default: `w-auto px-2 py-1`,
      icon: `aspect-square p-2`,
    },
  },
}

export function Button({ className, variant = 'default', size = 'default', ...props }: ButtonProps) {
  const { base, sizes } = variants[variant]
  return <UiButton className={cn(base, sizes[size], className)} {...props} />
}
