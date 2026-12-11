import { useState } from 'react'
import { useNavigate, useSearch } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { OTPInput, OTPInputGroup, OTPInputSeparator, OTPInputSlot } from '@/components/ui/otp-input'
import { ApiError, api } from '../lib/api'
import { translateError } from '../lib/errors'
import { useSession } from '../lib/session'

const CODE_LENGTH = 6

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
      <Field name="code" invalid={(errorCode !== null) || undefined} className="items-center">
        <FieldLabel>{t('login.code.label')}</FieldLabel>
        <OTPInput
          maxLength={CODE_LENGTH}
          value={code}
          onValueChange={setCode}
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
      <Button disabled={!complete} onClick={() => void submit()}>
        {t('login.submit.code')}
      </Button>
    </main>
  )
}
