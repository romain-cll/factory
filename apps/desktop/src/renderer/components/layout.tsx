import { Navigate, Outlet } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarProvider,
  useSidebar,
} from '@/components/sidebar'
import { Button } from '@/components/ui/button'
import { WorkspaceSwitcher } from '@/components/workspace-switcher'
import { useSession } from '@/lib/session'

export default function AppShell() {
  const ready = useSession((s) => s.ready)
  const authenticated = useSession((s) => s.authenticated)

  if (ready && !authenticated) return <Navigate to="/login" />

  return (
    <SidebarProvider>
      <Shell />
    </SidebarProvider>
  )
}

function Shell() {
  const { t } = useTranslation()
  const { toggle } = useSidebar()
  const logout = useSession((s) => s.logout)

  return (
    <div className="flex min-h-screen">
      <Sidebar>
        <SidebarHeader>
          <WorkspaceSwitcher />
        </SidebarHeader>
        <SidebarContent />
        <SidebarFooter>
          <Button variant="ghost" className="w-full justify-start" onClick={logout}>
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              aria-hidden="true"
              className="size-4"
            >
              <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
              <path d="m16 17 5-5-5-5" />
              <path d="M21 12H9" />
            </svg>
            {t('app.logout')}
          </Button>
        </SidebarFooter>
      </Sidebar>
      <main className="flex min-h-screen flex-1 flex-col">
        <div className="flex justify-start p-4">
          <Button variant="ghost" aria-label={t('app.sidebar.toggle')} onClick={toggle}>
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              aria-hidden="true"
              className="size-4"
            >
              <rect x="3" y="3" width="18" height="18" rx="2" />
              <path d="M9 3v18" />
            </svg>
          </Button>
        </div>
        <div className="flex-1">
          <Outlet />
        </div>
      </main>
    </div>
  )
}
