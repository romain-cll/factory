import { type ReactNode } from 'react'
import { Link, useLocation } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Icon } from '@/components/ui/icon'
import { AgentsIcon, LogsIcon } from '@/components/ui/icons'
import { Tree, TreeItem, TreeItemLabel } from '@/components/ui/tree'
import { cn } from '@/lib/utils'

function NavRow({ to, icon, children }: { to: '/logs' | '/agents'; icon: ReactNode; children: ReactNode }) {
  return (
    <TreeItem value={to}>
      <TreeItemLabel render={<Link to={to} />}>
        {icon}
        <span className="truncate">{children}</span>
      </TreeItemLabel>
    </TreeItem>
  )
}

export function SidebarNav({ className }: { className?: string }) {
  const { t } = useTranslation()
  const { pathname } = useLocation()

  return (
    <div className={cn(`shrink-0 px-(--inset-md) py-(--inset-md)`, className)}>
      <Tree aria-label={t('app.nav.standard')} className="gap-0.5" mode="none" current={pathname}>
        <NavRow to="/logs" icon={<Icon icon={LogsIcon} size="xs" />}>
          {t('app.nav.logs')}
        </NavRow>
        <NavRow to="/agents" icon={<Icon icon={AgentsIcon} size="xs" />}>
          {t('app.nav.agents')}
        </NavRow>
      </Tree>
    </div>
  )
}
