import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

type PartProps = {
  children?: ReactNode
  className?: string
}

export function AppShell({ children, className }: PartProps) {
  return (
    <section className={cn(`flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden`, className)}>
      {children}
    </section>
  )
}

export function AppShellHeader({ children, className }: PartProps) {
  return <header className={cn(`min-w-0 shrink-0`, className)}>{children}</header>
}

export function AppShellContent({ children, className }: PartProps) {
  return (
    <div className={cn(`flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden`, className)}>{children}</div>
  )
}
