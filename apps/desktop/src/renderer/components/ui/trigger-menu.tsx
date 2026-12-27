import { type ComponentProps, type ReactNode } from 'react'
import {
  TriggerMenu as UiTriggerMenu,
  TriggerMenuContent as UiTriggerMenuContent,
  TriggerMenuEmpty as UiTriggerMenuEmpty,
  TriggerMenuInput as UiTriggerMenuInput,
  TriggerMenuItem as UiTriggerMenuItem,
  TriggerMenuList as UiTriggerMenuList,
  TriggerMenuStatus as UiTriggerMenuStatus,
  type TriggerMenuProps,
} from '@ui-sdk/react/trigger-menu'
import { cn } from '@/lib/utils'

export type { TriggerDefinition, TriggerMenuDataItem } from '@ui-sdk/react/trigger-menu'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

type TriggerMenuInputProps = Omit<ComponentProps<typeof UiTriggerMenuInput>, 'className'> & {
  className?: string
  children?: ReactNode
}

export function TriggerMenu(props: TriggerMenuProps) {
  return <UiTriggerMenu {...props} />
}

export function TriggerMenuInput({ className, ...props }: TriggerMenuInputProps) {
  return <UiTriggerMenuInput className={cn(`rounded-lg`, className)} {...props} />
}

export function TriggerMenuContent({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTriggerMenuContent>>) {
  return (
    <UiTriggerMenuContent
      className={cn(
        `min-w-56 rounded-lg border p-(--inset-sm)`,
        className,
      )}
      {...props}
    />
  )
}

export function TriggerMenuList({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTriggerMenuList>>) {
  return <UiTriggerMenuList className={cn(`flex max-h-64 flex-col overflow-y-auto`, className)} {...props} />
}

export function TriggerMenuItem({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTriggerMenuItem>>) {
  return (
    <UiTriggerMenuItem
      className={cn(
        `flex h-(--button-h-md) cursor-pointer items-center gap-2 rounded-md px-3 text-sm data-disabled:cursor-default data-disabled:opacity-50`,
        className,
      )}
      {...props}
    />
  )
}

export function TriggerMenuEmpty({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTriggerMenuEmpty>>) {
  return <UiTriggerMenuEmpty className={cn(`p-(--inset-sm) text-sm empty:p-0`, className)} {...props} />
}

export function TriggerMenuStatus({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTriggerMenuStatus>>) {
  return <UiTriggerMenuStatus className={cn(`sr-only`, className)} {...props} />
}
