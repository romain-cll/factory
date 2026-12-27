import { type ComponentProps, type ReactNode } from 'react'
import {
  Listbox as UiListbox,
  ListboxItem as UiListboxItem,
  ListboxItemIndicator as UiListboxItemIndicator,
} from '@ui-sdk/react/listbox'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

const listboxVariants = {
  default: `flex flex-col gap-0.5`,
  bare: `flex w-full max-w-none flex-col gap-0.5 rounded-none border-0 bg-transparent p-0`,
}

type ListboxProps = {
  className?: string
  children?: ReactNode
  label: string
  value?: string | null
  onValueChange?: (value: string | null) => void
  variant?: keyof typeof listboxVariants
}

export function Listbox({ className, children, label, value, onValueChange, variant = 'default' }: ListboxProps) {
  return (
    <UiListbox
      aria-label={label}
      multiple={false}
      activation="manual"
      value={value}
      onValueChange={(next) => onValueChange?.(next)}
      className={cn(listboxVariants[variant], className)}
    >
      {children}
    </UiListbox>
  )
}

export function ListboxItem({ className, ...props }: ClassNameProp<ComponentProps<typeof UiListboxItem>>) {
  return (
    <UiListboxItem
      className={cn(
        `flex h-(--button-h-md) cursor-default items-center gap-2 rounded-md px-3 text-sm data-selected:font-medium`,
        className,
      )}
      {...props}
    />
  )
}

export function ListboxItemIndicator({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiListboxItemIndicator>>) {
  return <UiListboxItemIndicator className={cn(`ml-auto shrink-0`, className)} {...props} />
}
