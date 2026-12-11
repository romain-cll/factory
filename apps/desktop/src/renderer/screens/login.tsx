import { useState } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@ui-sdk/react/button'
import { Field, FieldError, FieldLabel } from '@ui-sdk/react/field'
import { Input } from '@ui-sdk/react/input'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

export default function Login() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [email, setEmail] = useState('')
  const [touched, setTouched] = useState(false)
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const valid = email !== '' && EMAIL_RE.test(email)
  const showError = touched && email !== '' && !valid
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

  return (
    <main className="mx-auto flex min-h-screen w-full max-w-sm flex-col justify-center gap-4 p-6 text-center">
      <h1 className="text-xl font-semibold">{t('login.title')}</h1>
      <Field
        name="email"
        invalid={(showError || errorCode !== null) || undefined}
        className="flex w-full flex-col items-center gap-2"
      >
        <FieldLabel>{t('login.email.label')}</FieldLabel>
        <Input
          type="email"
          autoFocus
          placeholder={t('login.email.placeholder')}
          value={email}
          onValueChange={setEmail}
          onBlur={() => setTouched(true)}
          className={`w-full rounded-lg border bg-white px-3 py-2 text-sm outline-none focus-visible:ring-2 ${border} ${ring}`}
        />
        <FieldError className="text-sm text-red-600">
          {showError ? t('login.email.invalid') : errorCode ? translateError(errorCode) : ''}
        </FieldError>
      </Field>
      <Button
        disabled={!valid}
        onClick={() => void submit()}
        className="w-full rounded-lg bg-neutral-900 px-4 py-2 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50"
      >
        {t('login.submit.code')}
      </Button>
    </main>
  )
}
