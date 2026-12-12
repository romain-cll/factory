import { type ComponentProps } from 'react'
import { Textarea as UiTextarea } from '@ui-sdk/react/textarea'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Textarea({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTextarea>>) {
  return (
    <UiTextarea
      className={cn(
        `w-full resize-none bg-transparent px-1 py-0 text-sm text-neutral-800 outline-none placeholder:text-neutral-400`,
        className,
      )}
      {...props}
    />
  )
}
