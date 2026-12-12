import { useEffect, useState, type FormEvent } from 'react'
import { Navigate, useNavigate } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { Input, InputClear, InputGroup } from '@/components/ui/input'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'
import { useSession } from '../lib/session'
import { useSignup } from '../lib/signup'

const USERNAME_RE = /^[a-z0-9_-]{3,30}$/
const CHECK_DELAY_MS = 300

type Availability = 'idle' | 'checking' | 'available' | 'taken' | 'invalid'

export default function Username() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const setSession = useSession((s) => s.setSession)
  const ready = useSession((s) => s.ready)
  const authenticated = useSession((s) => s.authenticated)
  const pending = useSignup((s) => s.pending)
  const clearSignup = useSignup((s) => s.clear)
  const [value, setValue] = useState('')
  const [touched, setTouched] = useState(false)
  const [focused, setFocused] = useState(false)
  const [availability, setAvailability] = useState<Availability>('idle')
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const tooShort = touched && !focused && value !== '' && value.length < 3
  const rejected = availability === 'taken' || availability === 'invalid' || tooShort
  const invalid = rejected || errorCode !== null
  const tone = invalid
    ? 'border-red-500 has-[input:focus-visible]:ring-red-500/30'
    : availability === 'available'
      ? 'border-green-500 has-[input:focus-visible]:ring-green-500/30'
      : 'border-neutral-300 has-[input:focus-visible]:ring-neutral-400/40'

  useEffect(() => {
    if (!USERNAME_RE.test(value)) {
      setAvailability('idle')
      return
    }
    setAvailability('checking')
    let active = true
    const timer = setTimeout(() => {
      api
        .usernameAvailable(value)
        .then((res) => {
          if (!active) return
          setAvailability(res.valid ? (res.available ? 'available' : 'taken') : 'invalid')
        })
        .catch(() => {
          if (active) setAvailability('idle')
        })
    }, CHECK_DELAY_MS)
    return () => {
      active = false
      clearTimeout(timer)
    }
  }, [value])

  const submit = async () => {
    if (!pending || submitting) return
    setSubmitting(true)
    setErrorCode(null)
    try {
      const res = await api.verifyCode(pending.email, pending.code, value)
      if (res.status === 'authenticated') {
        clearSignup()
        setSession(res.access_token, res.refresh_token)
        await navigate({ to: '/' })
      } else {
        setErrorCode('internal')
      }
    } catch (e) {
      setErrorCode(e instanceof ApiError ? e.code : 'internal')
    } finally {
      setSubmitting(false)
    }
  }

  const onSubmit = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    if (availability === 'available') void submit()
  }

  if (ready && authenticated) return <Navigate to="/" />
  if (!pending) return <Navigate to="/login" />

  const message = rejected
    ? t(availability === 'taken' ? 'login.username.taken' : 'login.username.invalid')
    : errorCode
      ? translateError(errorCode)
      : ''

  return (
    <main className="mx-auto flex min-h-screen w-full max-w-sm flex-col justify-center gap-4 p-(--inset-lg) text-center">
      <form className="flex flex-col gap-4" onSubmit={onSubmit}>
        <h1 className="text-xl font-semibold">{t('login.username.title')}</h1>
        <Field name="username" invalid={invalid || undefined} className="items-center">
          <FieldLabel className="self-stretch text-left">{t('login.username.label')}</FieldLabel>
          <InputGroup className={tone}>
            <span className="text-neutral-400">@</span>
            <Input
              variant="bare"
              autoFocus
              autoComplete="username"
              value={value}
              onValueChange={(next) => {
                setErrorCode(null)
                setValue(next.toLowerCase().replace(/[^a-z0-9_-]/g, ''))
              }}
              onFocus={() => setFocused(true)}
              onBlur={() => {
                setFocused(false)
                setTouched(true)
              }}
            />
            <InputClear aria-label={t('login.username.clear')}>
              <svg
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                aria-hidden="true"
                className="size-4"
              >
                <path d="M18 6 6 18" />
                <path d="m6 6 12 12" />
              </svg>
            </InputClear>
          </InputGroup>
          <FieldError>{message}</FieldError>
        </Field>
        <Button type="submit" className="w-full" disabled={availability !== 'available'}>
          {t('login.submit.username')}
        </Button>
      </form>
    </main>
  )
}
