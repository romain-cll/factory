import { useState } from 'react'
import { useNavigate, useSearch } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@ui-sdk/react/button'
import { Field, FieldError, FieldLabel } from '@ui-sdk/react/field'
import { OTPInput, OTPInputGroup, OTPInputSeparator, OTPInputSlot } from '@ui-sdk/react/otp-input'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'
import { useSession } from '../lib/session'

const CODE_LENGTH = 6

const slotClass = `h-11 w-9 rounded-lg border border-neutral-300 bg-white text-center text-sm data-filled:border-neutral-500 data-active:border-neutral-900 data-[invalid]:border-red-500`

export default function Otp() {
  const { t } = useTranslation()
  const { email } = useSearch({ from: '/otp' })
  const navigate = useNavigate()
  const setSession = useSession((s) => s.setSession)
  const [code, setCode] = useState('')
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const complete = code.length === CODE_LENGTH

  const submit = async () => {
    try {
      const res = await api.verifyCode(email, code)
      if (res.status === 'authenticated') {
        setSession(res.access_token, res.refresh_token)
        await navigate({ to: '/' })
      } else {
        setErrorCode('internal')
      }
    } catch (e) {
      setErrorCode(e instanceof ApiError ? e.code : 'internal')
    }
  }

  return (
    <main className="mx-auto flex min-h-screen w-full max-w-sm flex-col justify-center gap-4 p-6 text-center">
      <h1 className="text-xl font-semibold">{t('login.title')}</h1>
      <Field
        name="code"
        invalid={(errorCode !== null) || undefined}
        className="flex w-full flex-col items-center gap-2"
      >
        <FieldLabel>{t('login.code.label')}</FieldLabel>
        <OTPInput
          maxLength={CODE_LENGTH}
          value={code}
          onValueChange={setCode}
          autoFocus
          textAlign="center"
          className="flex justify-center gap-3"
        >
          <OTPInputGroup className="flex gap-2">
            <OTPInputSlot index={0} className={slotClass} />
            <OTPInputSlot index={1} className={slotClass} />
            <OTPInputSlot index={2} className={slotClass} />
          </OTPInputGroup>
          <OTPInputSeparator className="text-neutral-400">-</OTPInputSeparator>
          <OTPInputGroup className="flex gap-2">
            <OTPInputSlot index={3} className={slotClass} />
            <OTPInputSlot index={4} className={slotClass} />
            <OTPInputSlot index={5} className={slotClass} />
          </OTPInputGroup>
        </OTPInput>
        <FieldError className="text-sm text-red-600">
          {errorCode ? translateError(errorCode) : ''}
        </FieldError>
      </Field>
      <Button
        disabled={!complete}
        onClick={() => void submit()}
        className="w-full rounded-lg bg-neutral-900 px-4 py-2 text-sm font-medium text-white hover:bg-neutral-700 data-disabled:opacity-50"
      >
        {t('login.submit.code')}
      </Button>
    </main>
  )
}
