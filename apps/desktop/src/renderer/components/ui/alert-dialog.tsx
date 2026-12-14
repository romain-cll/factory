import { type ComponentProps } from 'react'
import {
  AlertDialog as UiAlertDialog,
  AlertDialogBackdrop as UiAlertDialogBackdrop,
  AlertDialogClose as UiAlertDialogClose,
  AlertDialogContent as UiAlertDialogContent,
  AlertDialogDescription as UiAlertDialogDescription,
  AlertDialogTitle as UiAlertDialogTitle,
} from '@ui-sdk/react/alert-dialog'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function AlertDialog(props: ComponentProps<typeof UiAlertDialog>) {
  return <UiAlertDialog {...props} />
}

export function AlertDialogBackdrop({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAlertDialogBackdrop>>) {
  return <UiAlertDialogBackdrop className={cn(`fixed inset-0 z-40 bg-scrim/25`, className)} {...props} />
}

export function AlertDialogContent({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAlertDialogContent>>) {
  return (
    <UiAlertDialogContent
      className={cn(
        `fixed inset-0 z-50 m-auto flex h-fit w-[min(24rem,92vw)] flex-col rounded-2xl border border-border bg-popover text-sm text-popover-foreground shadow-xl outline-none`,
        className,
      )}
      {...props}
    />
  )
}

export function AlertDialogHeader({ className, ...props }: ClassNameProp<ComponentProps<'div'>>) {
  return <div className={cn(`flex flex-col gap-(--inset-sm) p-(--inset-lg)`, className)} {...props} />
}

export function AlertDialogFooter({ className, ...props }: ClassNameProp<ComponentProps<'div'>>) {
  return (
    <div
      className={cn(`flex justify-end gap-(--inset-md) px-(--inset-lg) pb-(--inset-lg)`, className)}
      {...props}
    />
  )
}

export function AlertDialogTitle({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAlertDialogTitle>>) {
  return <UiAlertDialogTitle className={cn(`text-base font-semibold`, className)} {...props} />
}

export function AlertDialogDescription({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAlertDialogDescription>>) {
  return <UiAlertDialogDescription className={cn(`text-sm text-muted-foreground`, className)} {...props} />
}

export function AlertDialogClose({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAlertDialogClose>>) {
  return (
    <UiAlertDialogClose
      className={cn(
        `cursor-pointer rounded-sm border border-input p-1.5 text-sm font-medium text-foreground outline-none hover:bg-foreground/10 focus-visible:ring-2 focus-visible:ring-ring/40`,
        className,
      )}
      {...props}
    />
  )
}
