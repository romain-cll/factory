import { Navigate, Outlet } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarNav,
  SidebarProvider,
  useSidebar,
} from '@/components/sidebar'
import { ChannelTree } from '@/components/channel-tree'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { SidebarIcon } from '@/components/ui/icons'
import { Separator } from '@/components/ui/separator'
import { UserMenu } from '@/components/user-menu'
import { WorkspaceSettings } from '@/components/workspace-settings'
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
    <div className="flex h-screen overflow-hidden">
      <Sidebar>
        <SidebarHeader className="flex items-center gap-(--inset-sm)">
          <div className="min-w-0 flex-1">
            <WorkspaceSwitcher />
          </div>
          <WorkspaceSettings />
        </SidebarHeader>
        <SidebarContent>
          <SidebarNav />
          <ChannelTree />
        </SidebarContent>
        <Separator />
        <SidebarFooter>
          <UserMenu />
        </SidebarFooter>
      </Sidebar>
      <main className="flex h-screen flex-1 flex-col">
        <div className="flex items-center gap-2 p-(--inset-md)">
          <Button variant="ghost" size="md" aria-label={t('app.sidebar.toggle')} onClick={toggle}>
            <Icon icon={SidebarIcon} />
          </Button>
        </div>
        <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden p-(--inset-md)">
          <Outlet />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-(--inset-md) top-(--inset-md) h-5 bg-gradient-to-b from-background to-transparent"
          />
        </div>
      </main>
    </div>
  )
}
