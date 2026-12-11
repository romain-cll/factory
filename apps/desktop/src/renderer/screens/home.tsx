import { Navigate } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { api } from '../lib/api'
import { useSession } from '../lib/session'

export default function Home() {
  const { t } = useTranslation()
  const ready = useSession((s) => s.ready)
  if (ready && !api.hasSession()) return <Navigate to="/login" />
  return <h1>{t('home.title')}</h1>
}
