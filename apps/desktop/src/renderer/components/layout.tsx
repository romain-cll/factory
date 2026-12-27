import { Navigate, Outlet } from '@tanstack/react-router'
import { AppShell, AppShellContent, AppShellHeader } from '@/components/app-shell'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarNavigation,
  SidebarProvider,
  SidebarToggle,
} from '@/components/sidebar'
import { Separator } from '@/components/ui/separator'
import { UserMenu } from '@/components/user-menu'
import { WorkspaceSettings } from '@/components/workspace-settings'
import { WorkspaceSwitcher } from '@/components/workspace-switcher'
import { useSession } from '@/lib/session'

export default function AppLayout() {
  const ready = useSession((s) => s.ready)
  const authenticated = useSession((s) => s.authenticated)

  if (ready && !authenticated) return <Navigate to="/login" />

  return (
    <SidebarProvider>
      <Shell />
    </SidebarProvider>
  )
}

export function DefaultAppShell() {
  return (
    <AppShell>
      <AppShellHeader>
        <div className="flex items-center gap-2 p-(--inset-md)">
          <SidebarToggle />
        </div>
      </AppShellHeader>
      <AppShellContent>
        <Outlet />
      </AppShellContent>
    </AppShell>
  )
}

function Shell() {
  return (
    <div className="flex h-screen overflow-hidden pt-(--titlebar-height)">
      <Sidebar>
        <SidebarHeader className="flex items-center gap-(--inset-sm)">
          <div className="min-w-0 flex-1">
            <WorkspaceSwitcher />
          </div>
          <WorkspaceSettings />
        </SidebarHeader>
        <SidebarContent>
          <SidebarNavigation />
        </SidebarContent>
        <Separator />
        <SidebarFooter>
          <UserMenu />
        </SidebarFooter>
      </Sidebar>
      <main className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <Outlet />
      </main>
    </div>
  )
}
