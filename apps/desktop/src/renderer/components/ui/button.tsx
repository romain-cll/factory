import { type ComponentProps } from 'react'
import { Button as UiButton } from '@ui-sdk/react/button'
import { cn } from '@/lib/utils'

type ButtonVariant = 'default' | 'destructive' | 'ghost' | 'outline'
type ButtonSize = 'sm' | 'md' | 'icon-sm' | 'icon-md'

type ButtonProps = Omit<ComponentProps<typeof UiButton>, 'className'> & {
  className?: string
  variant?: ButtonVariant
  size?: ButtonSize
}

const base = `flex shrink-0 items-center justify-center gap-1.5 text-sm font-medium`

const dataVariants: Record<ButtonVariant, 'solid' | 'destructive' | 'ghost' | undefined> = {
  default: 'solid',
  destructive: 'destructive',
  ghost: 'ghost',
  outline: undefined,
}

const sizes: Record<ButtonSize, string> = {
  sm: `h-(--button-h-sm) rounded-xs px-2 py-0.5`,
  md: `h-(--button-h-md) rounded-md px-3 py-1.5`,
  'icon-sm': `size-(--button-h-sm) rounded-xs`,
  'icon-md': `size-(--button-h-md) rounded-md`,
}

export function Button({ className, variant = 'default', size = 'md', ...props }: ButtonProps) {
  return <UiButton {...props} data-variant={dataVariants[variant]} className={cn(base, sizes[size], className)} />
}
