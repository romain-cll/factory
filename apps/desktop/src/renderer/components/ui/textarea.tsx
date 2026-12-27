import { type ComponentProps } from 'react'
import { Textarea as UiTextarea } from '@ui-sdk/react/textarea'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

const variants = {
  bare: `w-full resize-none p-0 text-sm`,
  default: `w-full resize-none rounded-lg border px-3 py-2 text-sm`,
}

type TextareaProps = ClassNameProp<ComponentProps<typeof UiTextarea>> & {
  variant?: keyof typeof variants
}

export function Textarea({ className, variant = 'bare', ...props }: TextareaProps) {
  return <UiTextarea {...props} data-variant={variant} className={cn(variants[variant], className)} />
}
