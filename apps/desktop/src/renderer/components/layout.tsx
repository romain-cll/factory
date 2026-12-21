import { Navigate, Outlet } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarNavigation,
  SidebarProvider,
  useSidebar,
} from '@/components/sidebar'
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
          <SidebarNavigation />
        </SidebarContent>
        <Separator />
        <SidebarFooter>
          <UserMenu />
        </SidebarFooter>
      </Sidebar>
      <main className="flex h-screen flex-1 flex-col">
        <div className="flex items-center gap-2 p-(--inset-md)">
          <Button variant="ghost" size="icon-md" aria-label={t('app.sidebar.toggle')} onClick={toggle}>
            <Icon icon={SidebarIcon} />
          </Button>
          <Button type="button" variant="outline" className="ml-auto">
            {t('app.outlineSample')}
          </Button>
          <Button type="button" variant="outline">
            {t('app.outlineSampleHover')}
          </Button>
        </div>
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          <Outlet />
        </div>
      </main>
    </div>
  )
}
