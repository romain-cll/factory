import { type ComponentProps } from 'react'
import {
  Field as UiField,
  FieldDescription as UiFieldDescription,
  FieldError as UiFieldError,
  FieldLabel as UiFieldLabel,
} from '@ui-sdk/react/field'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Field({ className, ...props }: ClassNameProp<ComponentProps<typeof UiField>>) {
  return <UiField className={cn(`flex w-full flex-col gap-2`, className)} {...props} />
}

export function FieldLabel({ className, ...props }: ClassNameProp<ComponentProps<typeof UiFieldLabel>>) {
  return <UiFieldLabel className={cn(`text-sm font-medium`, className)} {...props} />
}

export function FieldError({ className, ...props }: ClassNameProp<ComponentProps<typeof UiFieldError>>) {
  return <UiFieldError className={cn(`text-sm text-destructive`, className)} {...props} />
}

export function FieldDescription({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiFieldDescription>>) {
  return <UiFieldDescription className={cn(`text-sm text-muted-foreground`, className)} {...props} />
}
