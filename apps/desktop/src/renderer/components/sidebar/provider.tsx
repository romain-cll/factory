import { createContext, useContext, useMemo, useState, type ReactNode } from 'react'

type SidebarState = {
  open: boolean
  toggle: () => void
}

const SidebarContext = createContext<SidebarState | null>(null)

export function SidebarProvider({ children, defaultOpen = true }: { children: ReactNode; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen)
  const value = useMemo<SidebarState>(
    () => ({ open, toggle: () => setOpen((current) => !current) }),
    [open],
  )
  return <SidebarContext.Provider value={value}>{children}</SidebarContext.Provider>
}

export function useSidebar() {
  const context = useContext(SidebarContext)
  if (!context) throw new Error('useSidebar must be used inside a SidebarProvider')
  return context
}
