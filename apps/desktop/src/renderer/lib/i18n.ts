import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import en from '../text/en'
import frFR from '../text/fr-FR'

declare module 'i18next' {
  interface CustomTypeOptions {
    resources: typeof en
    defaultNS: 'translation'
  }
}

void i18n.use(initReactI18next).init({
  resources: {
    en: { translation: en },
    'fr-FR': { translation: frFR },
  },
  lng: 'en',
  fallbackLng: 'en',
  keySeparator: false,
  nsSeparator: false,
  interpolation: { escapeValue: false },
})

export default i18n
