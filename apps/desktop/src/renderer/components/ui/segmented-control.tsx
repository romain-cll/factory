import { type ComponentProps } from 'react'
import {
  SegmentedControl as UiSegmentedControl,
  SegmentedControlIndicator as UiSegmentedControlIndicator,
  SegmentedControlItem as UiSegmentedControlItem,
} from '@ui-sdk/react/segmented-control'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function SegmentedControl<T extends string = string>({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiSegmentedControl<T>>>) {
  return <UiSegmentedControl<T> className={cn(`rounded-full`, className)} {...props} />
}

export function SegmentedControlIndicator({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiSegmentedControlIndicator>>) {
  return <UiSegmentedControlIndicator className={cn(`rounded-full`, className)} {...props} />
}

export function SegmentedControlItem({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiSegmentedControlItem>>) {
  return <UiSegmentedControlItem className={cn(`rounded-full`, className)} {...props} />
}
