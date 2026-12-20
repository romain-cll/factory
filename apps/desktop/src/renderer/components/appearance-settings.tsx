import { useTranslation } from 'react-i18next'
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field'
import {
  SegmentedControl,
  SegmentedControlIndicator,
  SegmentedControlItem,
} from '@/components/ui/segmented-control'
import { type ThemePreference, useTheme } from '@/lib/theme'

export function AppearanceSettings() {
  const { t } = useTranslation()
  const preference = useTheme((state) => state.preference)
  const setPreference = useTheme((state) => state.setPreference)
  const options: { value: ThemePreference; label: string }[] = [
    { value: 'system', label: t('settings.appearance.theme.system') },
    { value: 'light', label: t('settings.appearance.theme.light') },
    { value: 'dark', label: t('settings.appearance.theme.dark') },
  ]

  return (
    <Field>
      <FieldLabel>{t('settings.appearance.theme')}</FieldLabel>
      <SegmentedControl
        value={preference}
        onValueChange={(next) => next && setPreference(next)}
        className="w-full"
      >
        <SegmentedControlIndicator />
        {options.map((option) => (
          <SegmentedControlItem key={option.value} value={option.value}>
            {option.label}
          </SegmentedControlItem>
        ))}
      </SegmentedControl>
      <FieldDescription>{t('settings.appearance.theme.description')}</FieldDescription>
    </Field>
  )
}
