import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from '@tanstack/react-router'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'
import { useSession } from '../lib/session'

type Step = 'email' | 'code' | 'username'

export default function Login() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const setSession = useSession((s) => s.setSession)
  const [step, setStep] = useState<Step>('email')
  const [email, setEmail] = useState('')
  const [code, setCode] = useState('')
  const [username, setUsername] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const handleError = (e: unknown) => {
    if (e instanceof ApiError) setError(translateError(e.code))
    else setError(translateError('internal'))
  }

  const submitEmail = async () => {
    setBusy(true)
    setError(null)
    try {
      await api.requestCode(email)
      setStep('code')
    } catch (e) {
      handleError(e)
    } finally {
      setBusy(false)
    }
  }

  const submitCode = async (withUsername?: string) => {
    setBusy(true)
    setError(null)
    try {
      const res = await api.verifyCode(email, code, withUsername)
      if (res.status === 'authenticated') {
        setSession(res.access_token, res.refresh_token)
        void navigate({ to: '/' })
      } else {
        setStep('username')
      }
    } catch (e) {
      handleError(e)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center">
      <div className="w-full max-w-sm space-y-4">
        <h1 className="text-2xl font-semibold">{t('login.title')}</h1>
        {step === 'email' && (
          <div className="space-y-2">
            <Label htmlFor="email">{t('login.email.label')}</Label>
            <Input
              id="email"
              type="email"
              placeholder={t('login.email.placeholder')}
              value={email}
              onChange={(e) => setEmail(e.target.value)}
            />
            <Button className="w-full" disabled={busy} onClick={() => void submitEmail()}>
              {busy ? t('login.submitting') : t('login.submit.email')}
            </Button>
          </div>
        )}
        {step === 'code' && (
          <div className="space-y-2">
            <Label htmlFor="code">{t('login.code.label')}</Label>
            <Input
              id="code"
              inputMode="numeric"
              placeholder={t('login.code.placeholder')}
              value={code}
              onChange={(e) => setCode(e.target.value)}
            />
            <Button className="w-full" disabled={busy} onClick={() => void submitCode()}>
              {busy ? t('login.submitting') : t('login.submit.code')}
            </Button>
          </div>
        )}
        {step === 'username' && (
          <div className="space-y-2">
            <Label htmlFor="username">{t('login.username.label')}</Label>
            <Input
              id="username"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
            />
            <Button className="w-full" disabled={busy} onClick={() => void submitCode(username)}>
              {busy ? t('login.submitting') : t('login.submit.username')}
            </Button>
          </div>
        )}
        {error && <p className="text-sm text-destructive">{error}</p>}
      </div>
    </div>
  )
}
