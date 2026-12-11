import { useState } from 'react'
import { Navigate, Outlet } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { SidebarHeader } from '@/components/sidebar-header'
import { Button } from '@/components/ui/button'
import { useSession } from '@/lib/session'

export default function AppShell() {
  const { t } = useTranslation()
  const ready = useSession((s) => s.ready)
  const authenticated = useSession((s) => s.authenticated)
  const logout = useSession((s) => s.logout)
  const [sidebarOpen, setSidebarOpen] = useState(true)

  if (ready && !authenticated) return <Navigate to="/login" />

  return (
    <div className="flex min-h-screen">
      <aside
        className={`flex shrink-0 flex-col overflow-hidden border-r transition-all duration-200 ease-out motion-reduce:transition-none ${
          sidebarOpen ? 'w-64 border-neutral-200' : 'w-0 border-transparent'
        }`}
      >
        <SidebarHeader />
        <div className="flex-1" />
        <footer className="p-3">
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
        </footer>
      </aside>
      <main className="flex min-h-screen flex-1 flex-col">
        <div className="flex justify-start p-4">
          <Button
            variant="ghost"
            aria-label={t('app.sidebar.toggle')}
            onClick={() => setSidebarOpen((open) => !open)}
          >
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
