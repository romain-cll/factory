import { type ComponentProps } from 'react'
import {
  Input as UiInput,
  InputClear as UiInputClear,
  InputGroup as UiInputGroup,
} from '@ui-sdk/react/input'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

const inputVariants = {
  default: `w-full rounded-lg border bg-white px-3 py-2 text-sm outline-none focus-visible:ring-2`,
  bare: `min-w-0 flex-1 bg-transparent px-0 py-0 text-sm outline-none focus-visible:ring-0`,
}

export function Input({
  className,
  variant = 'default',
  ...props
}: ClassNameProp<ComponentProps<typeof UiInput>> & { variant?: keyof typeof inputVariants }) {
  return <UiInput className={cn(inputVariants[variant], className)} {...props} />
}

export function InputGroup({ className, ...props }: ClassNameProp<ComponentProps<typeof UiInputGroup>>) {
  return (
    <UiInputGroup
      className={cn(
        `flex w-full items-center gap-1 rounded-lg border bg-white px-3 py-2 text-sm has-[input:focus-visible]:ring-2`,
        className,
      )}
      {...props}
    />
  )
}

export function InputClear({ className, ...props }: ClassNameProp<ComponentProps<typeof UiInputClear>>) {
  return (
    <UiInputClear
      className={cn(`flex shrink-0 items-center rounded text-neutral-400 hover:text-neutral-700`, className)}
      {...props}
    />
  )
}
