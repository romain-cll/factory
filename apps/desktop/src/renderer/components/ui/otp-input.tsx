import { type ComponentProps } from 'react'
import {
  OTPInput as UiOTPInput,
  OTPInputGroup as UiOTPInputGroup,
  OTPInputSeparator as UiOTPInputSeparator,
  OTPInputSlot as UiOTPInputSlot,
} from '@ui-sdk/react/otp-input'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function OTPInput({ className, ...props }: ClassNameProp<ComponentProps<typeof UiOTPInput>>) {
  return <UiOTPInput className={cn(`flex justify-center gap-3`, className)} {...props} />
}

export function OTPInputGroup({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiOTPInputGroup>>) {
  return <UiOTPInputGroup className={cn(`flex gap-2`, className)} {...props} />
}

export function OTPInputSeparator({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiOTPInputSeparator>>) {
  return <UiOTPInputSeparator className={cn(`text-faint-foreground`, className)} {...props} />
}

export function OTPInputSlot({ className, ...props }: ClassNameProp<ComponentProps<typeof UiOTPInputSlot>>) {
  return (
    <UiOTPInputSlot
      className={cn(
        `flex h-(--control-h-xl) w-9 items-center justify-center rounded-md border border-input bg-background text-center text-sm data-filled:border-muted-foreground data-active:border-foreground data-[invalid]:border-destructive`,
        className,
      )}
      {...props}
    />
  )
}
