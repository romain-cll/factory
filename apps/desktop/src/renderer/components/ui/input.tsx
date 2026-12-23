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
  sm: `h-(--control-h-sm) rounded-lg px-2`,
  md: `h-(--control-h-md) rounded-lg px-3`,
}

const inputVariants = {
  default: `w-full border text-sm`,
  bare: `min-w-0 flex-1 p-0 text-sm`,
}

type InputProps = Omit<ComponentProps<typeof UiInput>, 'className' | 'size'> & {
  className?: string
  variant?: keyof typeof inputVariants
  size?: InputSize
}

export function Input({ className, variant = 'default', size = 'md', ...props }: InputProps) {
  const sizing = variant === 'default' ? inputSizes[size] : ''
  return <UiInput {...props} data-variant={variant} className={cn(inputVariants[variant], sizing, className)} />
}

export function InputGroup({
  className,
  size = 'md',
  ...props
}: ClassNameProp<ComponentProps<typeof UiInputGroup>> & { size?: InputSize }) {
  return (
    <UiInputGroup
      className={cn(
        `flex w-full items-center gap-1 border text-sm`,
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
      className={cn(`flex shrink-0 items-center rounded-full`, className)}
      {...props}
    />
  )
}
