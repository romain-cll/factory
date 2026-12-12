import { useState, type FormEvent } from 'react'
import { Navigate, useNavigate, useSearch } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { OTPInput, OTPInputGroup, OTPInputSeparator, OTPInputSlot } from '@/components/ui/otp-input'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'
import { useSession } from '../lib/session'
import { useSignup } from '../lib/signup'

const CODE_LENGTH = 6

export default function Otp() {
  const { t } = useTranslation()
  const { email } = useSearch({ from: '/otp' })
  const navigate = useNavigate()
  const setSession = useSession((s) => s.setSession)
  const ready = useSession((s) => s.ready)
  const authenticated = useSession((s) => s.authenticated)
  const startSignup = useSignup((s) => s.start)
  const [code, setCode] = useState('')
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const complete = code.length === CODE_LENGTH

  const submit = async (value: string) => {
    if (submitting) return
    setSubmitting(true)
    setErrorCode(null)
    try {
      const res = await api.verifyCode(email, value)
      if (res.status === 'authenticated') {
        setSession(res.access_token, res.refresh_token)
        await navigate({ to: '/' })
      } else {
        startSignup(email, value)
        await navigate({ to: '/username' })
      }
    } catch (e) {
      setErrorCode(e instanceof ApiError ? e.code : 'internal')
    } finally {
      setSubmitting(false)
    }
  }

  const onCodeChange = (value: string) => {
    setCode(value)
    if (value.length === CODE_LENGTH) void submit(value)
  }

  const onSubmit = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    if (complete) void submit(code)
  }

  if (ready && authenticated) return <Navigate to="/" />

  return (
    <main className="mx-auto flex min-h-screen w-full max-w-sm flex-col justify-center gap-4 p-(--inset-lg) text-center">
      <form className="flex flex-col gap-4" onSubmit={onSubmit}>
        <div className="flex justify-start">
          <Button
            variant="ghost"
            aria-label={t('common.back')}
            onClick={() => void navigate({ to: '/login' })}
          >
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              aria-hidden="true"
              className="size-4"
            >
              <path d="M19 12H5" />
              <path d="m12 19-7-7 7-7" />
            </svg>
            {t('common.back')}
          </Button>
        </div>
        <h1 className="text-xl font-semibold">{t('login.title')}</h1>
        <Field name="code" invalid={(errorCode !== null) || undefined} className="items-center">
          <FieldLabel className="self-stretch text-left">{t('login.code.label')}</FieldLabel>
          <OTPInput
            maxLength={CODE_LENGTH}
            value={code}
            onValueChange={onCodeChange}
            autoFocus
            textAlign="center"
          >
            <OTPInputGroup>
              <OTPInputSlot index={0} />
              <OTPInputSlot index={1} />
              <OTPInputSlot index={2} />
            </OTPInputGroup>
            <OTPInputSeparator>-</OTPInputSeparator>
            <OTPInputGroup>
              <OTPInputSlot index={3} />
              <OTPInputSlot index={4} />
              <OTPInputSlot index={5} />
            </OTPInputGroup>
          </OTPInput>
          <FieldError>{errorCode ? translateError(errorCode) : ''}</FieldError>
        </Field>
        <Button type="submit" className="w-full" disabled={!complete}>
          {t('login.submit.code')}
        </Button>
      </form>
    </main>
  )
}
