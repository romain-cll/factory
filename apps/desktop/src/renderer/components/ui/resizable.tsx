import { type ComponentProps } from 'react'
import {
  Resizable as UiResizable,
  ResizableHandle as UiResizableHandle,
  ResizablePanel as UiResizablePanel,
} from '@ui-sdk/react/resizable'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Resizable({ className, ...props }: ClassNameProp<ComponentProps<typeof UiResizable>>) {
  return (
    <UiResizable
      className={cn(
        `flex h-full min-h-0 min-w-0 flex-1 overflow-hidden rounded-none border-0`,
        className,
      )}
      {...props}
    />
  )
}

export function ResizablePanel({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiResizablePanel>>) {
  return (
    <UiResizablePanel
      className={cn(`isolate flex min-h-0 min-w-0 flex-col overflow-hidden p-0`, className)}
      {...props}
    />
  )
}

export function ResizableHandle({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiResizableHandle>>) {
  return (
    <UiResizableHandle
      className={cn(
        `h-full w-px shrink-0 bg-(--ui-border) hover:bg-(--ui-control-border-active) data-[dragging]:bg-(--ui-control-border-active) data-[hovering]:bg-(--ui-control-border-active) data-[orientation=vertical]:h-px data-[orientation=vertical]:w-full`,
        className,
      )}
      {...props}
    />
  )
}
