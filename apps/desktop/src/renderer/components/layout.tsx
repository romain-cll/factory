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
import { ChannelTree } from '@/components/channel-tree'
import { Button } from '@/components/ui/button'
import { Separator } from '@/components/ui/separator'
import { UserMenu } from '@/components/user-menu'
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

  return (
    <div className="flex min-h-screen">
      <Sidebar>
        <SidebarHeader>
          <WorkspaceSwitcher />
        </SidebarHeader>
        <SidebarContent>
          <ChannelTree />
        </SidebarContent>
        <Separator />
        <SidebarFooter>
          <UserMenu />
        </SidebarFooter>
      </Sidebar>
      <main className="flex h-screen flex-1 flex-col">
        <div className="flex items-center gap-2 p-(--inset-md)">
          <Button variant="ghost" size="icon" aria-label={t('app.sidebar.toggle')} onClick={toggle}>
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
          <Button size="xs">xs</Button>
          <Button size="sm">sm</Button>
          <Button size="md">md</Button>
          <Button variant="ghost" size="xs">
            xs
          </Button>
          <Button variant="ghost" size="sm">
            sm
          </Button>
          <Button variant="ghost" size="md">
            md
          </Button>
        </div>
        <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden p-(--inset-md)">
          <Outlet />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-(--inset-md) top-(--inset-md) h-5 bg-gradient-to-b from-white to-transparent"
          />
        </div>
      </main>
    </div>
  )
}
