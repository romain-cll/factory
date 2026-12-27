import type { ReactNode } from 'react'
import { SidebarToggle } from '@/components/sidebar'

type Props = {
  title: ReactNode
  actions?: ReactNode
  showSidebarToggle?: boolean
}

export function ChatHeader({ title, actions, showSidebarToggle = false }: Props) {
  return (
    <div className="flex items-center gap-2 p-(--inset-md)">
      {showSidebarToggle && <SidebarToggle />}
      <h1 className="min-w-0 flex-1 truncate text-sm font-medium">{title}</h1>
      {actions}
    </div>
  )
}
