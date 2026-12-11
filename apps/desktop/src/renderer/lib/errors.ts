import type { ErrorCode } from '../bindings/ErrorCode'
import i18n from './i18n'

export function translateError(code: string): string {
  const key = `errors.${code}` as `errors.${ErrorCode}`
  if (!i18n.exists(key)) return i18n.t('errors.internal')
  return i18n.t(key)
}
