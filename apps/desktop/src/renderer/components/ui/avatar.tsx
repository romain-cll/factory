import { type ComponentProps } from 'react'
import {
  Avatar as UiAvatar,
  AvatarFallback as UiAvatarFallback,
  AvatarImage as UiAvatarImage,
} from '@ui-sdk/react/avatar'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Avatar({ className, ...props }: ClassNameProp<ComponentProps<typeof UiAvatar>>) {
  return (
    <UiAvatar
      className={cn(
        `flex size-(--control-h-xs) shrink-0 items-center justify-center overflow-hidden rounded-full bg-primary text-2xs font-medium text-primary-foreground`,
        className,
      )}
      {...props}
    />
  )
}

export function AvatarImage({ className, ...props }: ClassNameProp<ComponentProps<typeof UiAvatarImage>>) {
  return <UiAvatarImage className={cn(`size-full object-cover`, className)} {...props} />
}

export function AvatarFallback({ className, ...props }: ClassNameProp<ComponentProps<typeof UiAvatarFallback>>) {
  return <UiAvatarFallback className={cn(`flex size-full items-center justify-center uppercase`, className)} {...props} />
}
