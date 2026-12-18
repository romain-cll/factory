import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { DataTable, type DataTableColumn } from '@/components/ui/data-table'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

type Event = Awaited<ReturnType<typeof api.listEvents>>[number]

export default function Logs() {
  const { t, i18n } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const { data: events } = useQuery({
    queryKey: ['events'],
    queryFn: () => api.listEvents({ limit: 200 }),
    enabled: authenticated,
    gcTime: 0,
  })

  const when = (event: Event) =>
    new Intl.DateTimeFormat(i18n.language, { dateStyle: 'short', timeStyle: 'medium' }).format(
      new Date(event.created_at),
    )

  const detail = (event: Event) => {
    const json = JSON.stringify(event.data)
    return json === '{}' ? t('logs.none') : json
  }

  const reference = (event: Event) => {
    const id = event.session_id ?? event.channel_id ?? null
    return id === null ? t('logs.none') : id.slice(0, 8)
  }

  const columns: [DataTableColumn<Event>, ...DataTableColumn<Event>[]] = [
    {
      key: 'created_at',
      header: t('logs.column.when'),
      cell: (event) => (
        <time dateTime={event.created_at} className="whitespace-nowrap">
          {when(event)}
        </time>
      ),
      sortValue: (event) => event.created_at,
    },
    {
      key: 'category',
      header: t('logs.column.category'),
      cell: (event) => event.category,
      sortValue: (event) => event.category,
    },
    {
      key: 'type',
      header: t('logs.column.type'),
      cell: (event) => event.type,
      sortValue: (event) => event.type,
    },
    {
      key: 'reference',
      header: t('logs.column.reference'),
      cell: (event) => (
        <span className="font-mono text-xs text-faint-foreground">{reference(event)}</span>
      ),
    },
    {
      key: 'data',
      header: t('logs.column.details'),
      cell: (event) => (
        <span className="block max-w-80 truncate font-mono text-xs text-faint-foreground">
          {detail(event)}
        </span>
      ),
    },
  ]

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-(--inset-lg) px-(--inset-md) pt-(--inset-md)">
      <div className="flex items-center justify-between gap-(--inset-md)">
        <h1 className="text-base font-semibold text-foreground">{t('logs.title')}</h1>
        <span className="text-xs text-faint-foreground">
          {t('logs.count', { value: events?.length ?? 0 })}
        </span>
      </div>
      <DataTable
        label={t('logs.title')}
        columns={columns}
        rows={events}
        getRowId={(event) => event.id}
        defaultSort={{ key: 'created_at', direction: 'desc' }}
        empty={t('logs.empty')}
        loading={t('common.loading')}
      />
    </div>
  )
}
