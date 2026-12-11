import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@ui-sdk/react/button'
import { Field, FieldError, FieldLabel } from '@ui-sdk/react/field'
import { Input } from '@ui-sdk/react/input'

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

export default function Login() {
  const { t } = useTranslation()
  const [email, setEmail] = useState('')
  const [touched, setTouched] = useState(false)
  const valid = email !== '' && EMAIL_RE.test(email)
  const showError = touched && email !== '' && !valid
  const border = showError ? 'border-red-500' : valid ? 'border-green-500' : 'border-neutral-300'
  const ring = showError
    ? 'focus-visible:ring-red-500/30'
    : valid
      ? 'focus-visible:ring-green-500/30'
      : 'focus-visible:ring-neutral-400/40'

  return (
    <main className="mx-auto flex min-h-screen w-full max-w-sm flex-col justify-center gap-4 p-6">
      <h1 className="text-xl font-semibold">{t('login.title')}</h1>
      <Field name="email" invalid={showError || undefined}>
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
        <FieldError className="text-sm text-red-600">{t('login.email.invalid')}</FieldError>
      </Field>
      <Button
        disabled={!valid}
        className="rounded-lg bg-neutral-900 px-4 py-2 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50"
      >
        {t('login.submit.code')}
      </Button>
    </main>
  )
}
