import { type ComponentProps, type ReactNode } from 'react'
import {
  Listbox as UiListbox,
  ListboxItem as UiListboxItem,
  ListboxItemIndicator as UiListboxItemIndicator,
} from '@ui-sdk/react/listbox'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

type ListboxProps = {
  className?: string
  children?: ReactNode
  label: string
  value?: string | null
  onValueChange?: (value: string | null) => void
}

export function Listbox({ className, children, label, value, onValueChange }: ListboxProps) {
  return (
    <UiListbox
      aria-label={label}
      multiple={false}
      activation="manual"
      value={value}
      onValueChange={(next) => onValueChange?.(next)}
      className={cn(`flex flex-col gap-0.5 outline-none`, className)}
    >
      {children}
    </UiListbox>
  )
}

export function ListboxItem({ className, ...props }: ClassNameProp<ComponentProps<typeof UiListboxItem>>) {
  return (
    <UiListboxItem
      className={cn(
        `flex h-(--control-h-md) cursor-default items-center gap-2 rounded-control px-2 text-sm outline-none data-highlighted:bg-neutral-100 data-selected:font-medium`,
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
  return <UiListboxItemIndicator className={cn(`ml-auto shrink-0 text-neutral-900`, className)} {...props} />
}
