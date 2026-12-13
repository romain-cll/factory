import { type ComponentProps } from 'react'
import { Textarea as UiTextarea } from '@ui-sdk/react/textarea'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Textarea({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTextarea>>) {
  return (
    <UiTextarea
      className={cn(
        `w-full resize-none bg-transparent p-0 text-sm text-foreground outline-none placeholder:text-faint-foreground`,
        className,
      )}
      {...props}
    />
  )
}
