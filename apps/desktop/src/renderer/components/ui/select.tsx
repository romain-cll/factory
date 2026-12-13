import { type ComponentProps, type ReactNode } from 'react'
import {
  Select as UiSelect,
  SelectContent as UiSelectContent,
  SelectItem as UiSelectItem,
  SelectItemIndicator as UiSelectItemIndicator,
  SelectTrigger as UiSelectTrigger,
  SelectValue as UiSelectValue,
  type SelectProps,
} from '@ui-sdk/react/select'
import { Icon } from '@/components/ui/icon'
import { CheckIcon, ChevronDownIcon } from '@/components/ui/icons'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Select(props: SelectProps) {
  return <UiSelect {...props} />
}

type SelectTriggerProps = Omit<ComponentProps<typeof UiSelectTrigger>, 'className' | 'children'> & {
  className?: string
  children?: ReactNode
}

export function SelectTrigger({ className, children, ...props }: SelectTriggerProps) {
  return (
    <UiSelectTrigger
      className={cn(
        `flex h-(--control-h-md) w-full cursor-pointer items-center justify-between gap-2 rounded-md border border-input bg-background px-3 text-left text-sm text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring/40 data-placeholder:text-faint-foreground`,
        className,
      )}
      {...props}
    >
      {children}
      <Icon icon={ChevronDownIcon} className="text-faint-foreground" />
    </UiSelectTrigger>
  )
}

export function SelectValue({ className, ...props }: ClassNameProp<ComponentProps<typeof UiSelectValue>>) {
  return <UiSelectValue className={cn(`min-w-0 truncate`, className)} {...props} />
}

export function SelectContent({ className, ...props }: ClassNameProp<ComponentProps<typeof UiSelectContent>>) {
  return (
    <UiSelectContent
      className={cn(
        `min-w-(--anchor-width) rounded-xl border border-border bg-popover p-(--inset-sm) text-popover-foreground shadow-lg outline-none`,
        className,
      )}
      {...props}
    />
  )
}

export function SelectItem({ className, ...props }: ClassNameProp<ComponentProps<typeof UiSelectItem>>) {
  return (
    <UiSelectItem
      className={cn(
        `flex h-(--control-h-md) cursor-pointer items-center gap-2 rounded-md px-2 text-sm text-popover-foreground outline-none data-highlighted:bg-foreground/10 data-disabled:cursor-default data-disabled:opacity-50`,
        className,
      )}
      {...props}
    />
  )
}

export function SelectItemIndicator({
  className,
  children,
  ...props
}: ClassNameProp<ComponentProps<typeof UiSelectItemIndicator>>) {
  return (
    <UiSelectItemIndicator className={cn(`ml-auto shrink-0 text-foreground`, className)} {...props}>
      {children ?? <Icon icon={CheckIcon} />}
    </UiSelectItemIndicator>
  )
}
