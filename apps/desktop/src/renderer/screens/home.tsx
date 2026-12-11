import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { api } from '../lib/api'

export default function Home() {
  const { t } = useTranslation()
  const channels = useQuery({ queryKey: ['channels'], queryFn: () => api.listChannels() })
  const agents = useQuery({ queryKey: ['agents'], queryFn: () => api.listAgents() })
  const runs = useQuery({ queryKey: ['runs'], queryFn: () => api.listRuns() })
  const secrets = useQuery({ queryKey: ['secrets'], queryFn: () => api.listSecrets() })

  const stats = [
    { label: t('home.channels'), value: channels.data?.length ?? 0 },
    { label: t('home.agents'), value: agents.data?.length ?? 0 },
    { label: t('home.runs'), value: runs.data?.length ?? 0 },
    { label: t('home.secrets'), value: secrets.data?.length ?? 0 },
  ]

  return (
    <div className="p-6">
      <h1 className="mb-4 text-xl font-semibold">{t('home.title')}</h1>
      <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
        {stats.map((s) => (
          <Card key={s.label}>
            <CardHeader>
              <CardTitle className="text-sm font-medium text-muted-foreground">{s.label}</CardTitle>
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold">{s.value}</div>
            </CardContent>
          </Card>
        ))}
      </div>
    </div>
  )
}
