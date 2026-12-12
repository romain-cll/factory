import { useState, type FormEvent } from 'react'
import { Navigate, useNavigate } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'
import { useSession } from '../lib/session'

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

export default function Login() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [email, setEmail] = useState('')
  const [touched, setTouched] = useState(false)
  const [focused, setFocused] = useState(false)
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const ready = useSession((s) => s.ready)
  const authenticated = useSession((s) => s.authenticated)
  const valid = email !== '' && EMAIL_RE.test(email)
  const showError = touched && !focused && email !== '' && !valid
  const border = showError ? 'border-red-500' : valid ? 'border-green-500' : 'border-neutral-300'
  const ring = showError
    ? 'focus-visible:ring-red-500/30'
    : valid
      ? 'focus-visible:ring-green-500/30'
      : 'focus-visible:ring-neutral-400/40'

  const submit = async () => {
    try {
      await api.requestCode(email)
      await navigate({ to: '/otp', search: { email } })
    } catch (e) {
      setErrorCode(e instanceof ApiError ? e.code : 'internal')
    }
  }

  const onSubmit = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    if (valid) void submit()
  }

  if (ready && authenticated) return <Navigate to="/" />

  return (
    <main className="mx-auto flex min-h-screen w-full max-w-sm flex-col justify-center gap-4 p-(--inset-lg) text-center">
      <form className="flex flex-col gap-4" onSubmit={onSubmit}>
        <h1 className="text-xl font-semibold">{t('login.title')}</h1>
        <Field
          name="email"
          invalid={(showError || errorCode !== null) || undefined}
          className="items-center"
        >
          <FieldLabel className="self-stretch text-left">{t('login.email.label')}</FieldLabel>
          <Input
            type="email"
            autoFocus
            placeholder={t('login.email.placeholder')}
            value={email}
            onValueChange={setEmail}
            onFocus={() => setFocused(true)}
            onBlur={() => {
              setFocused(false)
              setTouched(true)
            }}
            className={`${border} ${ring}`}
          />
          <FieldError>
            {showError ? t('login.email.invalid') : errorCode ? translateError(errorCode) : ''}
          </FieldError>
        </Field>
        <Button type="submit" className="w-full" disabled={!valid}>
          {t('login.submit.code')}
        </Button>
      </form>
    </main>
  )
}
