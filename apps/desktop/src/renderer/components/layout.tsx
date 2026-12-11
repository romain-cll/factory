import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, Navigate, Outlet, useNavigate } from '@tanstack/react-router'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Separator } from '@/components/ui/separator'
import { ScrollArea } from '@/components/ui/scroll-area'
import { api } from '../lib/api'
import { useSession } from '../lib/session'
import { WsClient } from '../lib/ws'

const baseLink = 'block rounded-md px-2 py-1 text-sm hover:bg-accent'
const activeProps = { className: 'bg-accent font-medium' }

export default function Shell() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const qc = useQueryClient()
  const ready = useSession((s) => s.ready)
  const restore = useSession((s) => s.restore)
  const logout = useSession((s) => s.logout)
  const channels = useQuery({
    queryKey: ['channels'],
    queryFn: () => api.listChannels(),
    enabled: ready && api.hasSession(),
  })

  useEffect(() => {
    void restore()
  }, [restore])

  useEffect(() => {
    if (!ready || !api.hasSession()) return
    const ws = new WsClient(() => api.wsUrl(), () => {
      void qc.invalidateQueries({ queryKey: ['channels'] })
      void qc.invalidateQueries({ queryKey: ['messages'] })
      void qc.invalidateQueries({ queryKey: ['runs'] })
    })
    ws.connect()
    for (const channel of channels.data ?? []) ws.subscribe(channel.id)
    return () => ws.close()
  }, [ready, channels.data, qc])

  if (!ready) {
    return <div className="flex min-h-screen items-center justify-center">{t('common.loading')}</div>
  }
  if (!api.hasSession()) return <Navigate to="/login" />

  return (
    <div className="flex h-screen">
      <aside className="flex w-64 flex-col border-r">
        <div className="p-3 text-sm font-semibold">Factory</div>
        <ScrollArea className="flex-1">
          <nav className="space-y-1 px-2 text-sm">
            <Link to="/" className={baseLink} activeProps={activeProps}>
              {t('app.nav.home')}
            </Link>
            <div className="pt-2 text-xs font-medium text-muted-foreground">{t('app.nav.channels')}</div>
            {(channels.data ?? []).map((c) => (
              <Link
                key={c.id}
                to="/channels/$channelId"
                params={{ channelId: c.id }}
                className={baseLink}
                activeProps={activeProps}
              >
                {`# ${c.name ?? c.id}`}
              </Link>
            ))}
            <Link to="/channels" className={baseLink} activeProps={activeProps}>
              {t('channels.new')}
            </Link>
            <Separator className="my-2" />
            <Link to="/agents" className={baseLink} activeProps={activeProps}>
              {t('app.nav.agents')}
            </Link>
            <Link to="/keys" className={baseLink} activeProps={activeProps}>
              {t('app.nav.keys')}
            </Link>
            <Link to="/model" className={baseLink} activeProps={activeProps}>
              {t('app.nav.model')}
            </Link>
          </nav>
        </ScrollArea>
        <div className="p-2">
          <Button
            variant="outline"
            className="w-full"
            onClick={() => {
              logout()
              void navigate({ to: '/login' })
            }}
          >
            {t('app.logout')}
          </Button>
        </div>
      </aside>
      <main className="flex-1 overflow-auto">
        <Outlet />
      </main>
    </div>
  )
}
