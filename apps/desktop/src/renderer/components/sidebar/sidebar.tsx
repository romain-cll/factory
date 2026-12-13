import { type ReactNode } from 'react'
import { cn } from '@/lib/utils'
import { useSidebar } from './provider'

type PartProps = {
  children?: ReactNode
  className?: string
}

export function Sidebar({ children, className }: PartProps) {
  const { open } = useSidebar()
  return (
    <aside
      data-slot="sidebar"
      data-state={open ? 'open' : 'closed'}
      className={cn(
        `flex shrink-0 flex-col overflow-hidden border-r bg-sidebar text-sidebar-foreground transition-all duration-200 ease-out motion-reduce:transition-none`,
        open ? 'w-64 border-sidebar-border' : 'w-0 border-transparent',
        className,
      )}
    >
      {children}
    </aside>
  )
}

export function SidebarHeader({ children, className }: PartProps) {
  return <div className={cn(`shrink-0 p-(--inset-md)`, className)}>{children}</div>
}

export function SidebarContent({ children, className }: PartProps) {
  return (
    <div className={cn(`flex min-h-0 flex-1 flex-col gap-(--inset-lg) overflow-hidden`, className)}>
      {children}
    </div>
  )
}

export function SidebarFooter({ children, className }: PartProps) {
  return <div className={cn(`shrink-0 p-(--inset-md)`, className)}>{children}</div>
}
