import { type ComponentProps } from 'react'
import {
  Dialog as UiDialog,
  DialogBackdrop as UiDialogBackdrop,
  DialogClose as UiDialogClose,
  DialogContent as UiDialogContent,
  DialogTitle as UiDialogTitle,
} from '@ui-sdk/react/dialog'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

type DialogSize = 'lg' | 'sm'

const dialogSizes: Record<DialogSize, string> = {
  lg: `h-[min(36rem,85vh)] w-[min(56rem,92vw)]`,
  sm: `h-fit w-[min(24rem,92vw)]`,
}

export function Dialog(props: ComponentProps<typeof UiDialog>) {
  return <UiDialog {...props} />
}

export function DialogBackdrop({ className, ...props }: ClassNameProp<ComponentProps<typeof UiDialogBackdrop>>) {
  return <UiDialogBackdrop className={cn(`fixed inset-0 z-40 bg-scrim/25`, className)} {...props} />
}

export function DialogContent({
  className,
  size = 'lg',
  ...props
}: ClassNameProp<ComponentProps<typeof UiDialogContent>> & { size?: DialogSize }) {
  return (
    <UiDialogContent
      className={cn(
        `fixed inset-0 z-50 m-auto flex flex-col overflow-hidden rounded-xl border border-border bg-popover p-0 text-sm shadow-xl outline-none`,
        dialogSizes[size],
        className,
      )}
      {...props}
    />
  )
}

export function DialogTitle({ className, ...props }: ClassNameProp<ComponentProps<typeof UiDialogTitle>>) {
  return <UiDialogTitle className={cn(`text-base font-semibold`, className)} {...props} />
}

export function DialogClose({ className, ...props }: ClassNameProp<ComponentProps<typeof UiDialogClose>>) {
  return (
    <UiDialogClose
      render={<Button variant="ghost" size="icon-sm" />}
      className={cn(`text-muted-foreground hover:text-foreground`, className)}
      {...props}
    />
  )
}
