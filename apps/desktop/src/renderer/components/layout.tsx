import { useState } from 'react'
import { Navigate, Outlet } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

export default function AppShell() {
  const { t } = useTranslation()
  const ready = useSession((s) => s.ready)
  const [sidebarOpen, setSidebarOpen] = useState(true)

  if (ready && !api.hasSession()) return <Navigate to="/login" />

  return (
    <div className="flex min-h-screen">
      <aside
        className={`shrink-0 overflow-hidden border-r transition-all duration-200 ease-out motion-reduce:transition-none ${
          sidebarOpen ? 'w-64 border-neutral-200' : 'w-0 border-transparent'
        }`}
      />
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
