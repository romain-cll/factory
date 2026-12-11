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
      <main className="flex min-h-screen flex-1 flex-col">
        <div className="flex justify-end p-4">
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
              <path d="M15 3v18" />
            </svg>
          </Button>
        </div>
        <div className="flex-1">
          <Outlet />
        </div>
      </main>
      {sidebarOpen ? <aside className="w-64 shrink-0 border-l border-neutral-200" /> : null}
    </div>
  )
}
