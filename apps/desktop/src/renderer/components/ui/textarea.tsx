import { type ComponentProps } from 'react'
import { Textarea as UiTextarea } from '@ui-sdk/react/textarea'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

const variants = {
  bare: `w-full resize-none bg-transparent p-0 text-sm text-foreground outline-none placeholder:text-faint-foreground`,
  default: `w-full resize-none rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground outline-none placeholder:text-faint-foreground focus-visible:ring-2 focus-visible:ring-ring/40`,
}

type TextareaProps = ClassNameProp<ComponentProps<typeof UiTextarea>> & {
  variant?: keyof typeof variants
}

export function Textarea({ className, variant = 'bare', ...props }: TextareaProps) {
  return <UiTextarea className={cn(variants[variant], className)} {...props} />
}
