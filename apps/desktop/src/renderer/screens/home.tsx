import { useTranslation } from 'react-i18next'

export default function Home() {
  const { t } = useTranslation()
  return (
    <div className="p-(--inset-md)">
      <h1>{t('home.title')}</h1>
    </div>
  )
}
