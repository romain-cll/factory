import { HugeiconsIcon, type HugeiconsIconProps } from '@hugeicons/react'
import { cn } from '@/lib/utils'

export type IconSize = 'xs' | 'sm' | 'md'

export type IconData = HugeiconsIconProps['icon']

const sizes: Record<IconSize, string> = {
  xs: `size-3`,
  sm: `size-4`,
  md: `size-5`,
}

type IconProps = Omit<HugeiconsIconProps, 'size'> & { size?: IconSize }

export function Icon({ size = 'sm', strokeWidth = 2, className, ...props }: IconProps) {
  return (
    <HugeiconsIcon
      aria-hidden="true"
      strokeWidth={strokeWidth}
      className={cn(sizes[size], `shrink-0`, className)}
      {...props}
    />
  )
}
