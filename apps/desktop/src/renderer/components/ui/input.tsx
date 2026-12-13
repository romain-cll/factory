import { type ComponentProps } from 'react'
import {
  Input as UiInput,
  InputClear as UiInputClear,
  InputGroup as UiInputGroup,
} from '@ui-sdk/react/input'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

type InputSize = 'sm' | 'md'

const inputSizes: Record<InputSize, string> = {
  sm: `h-(--control-h-sm) rounded-sm px-2`,
  md: `h-(--control-h-md) rounded-md px-3`,
}

const inputVariants = {
  default: `w-full border bg-background text-sm outline-none focus-visible:ring-2`,
  bare: `min-w-0 flex-1 bg-transparent p-0 text-sm outline-none focus-visible:ring-0`,
}

type InputProps = Omit<ComponentProps<typeof UiInput>, 'className' | 'size'> & {
  className?: string
  variant?: keyof typeof inputVariants
  size?: InputSize
}

export function Input({ className, variant = 'default', size = 'md', ...props }: InputProps) {
  const sizing = variant === 'default' ? inputSizes[size] : ''
  return <UiInput className={cn(inputVariants[variant], sizing, className)} {...props} />
}

export function InputGroup({
  className,
  size = 'md',
  ...props
}: ClassNameProp<ComponentProps<typeof UiInputGroup>> & { size?: InputSize }) {
  return (
    <UiInputGroup
      className={cn(
        `flex w-full items-center gap-1 border bg-background text-sm has-[input:focus-visible]:ring-2`,
        inputSizes[size],
        className,
      )}
      {...props}
    />
  )
}

export function InputClear({ className, ...props }: ClassNameProp<ComponentProps<typeof UiInputClear>>) {
  return (
    <UiInputClear
      className={cn(`flex shrink-0 items-center rounded-sm text-faint-foreground hover:text-muted-foreground`, className)}
      {...props}
    />
  )
}
