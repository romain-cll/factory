import { create } from 'zustand'

export type ThemePreference = 'system' | 'light' | 'dark'

const storageKey = 'factory-theme-preference'

type ThemeState = {
  preference: ThemePreference
  setPreference: (preference: ThemePreference) => void
}

function isThemePreference(value: string | null): value is ThemePreference {
  return value === 'system' || value === 'light' || value === 'dark'
}

function readThemePreference(): ThemePreference {
  try {
    const value = localStorage.getItem(storageKey)
    return isThemePreference(value) ? value : 'system'
  } catch {
    return 'system'
  }
}

function applyThemePreference(preference: ThemePreference) {
  document.documentElement.dataset.theme = preference
}

export const useTheme = create<ThemeState>((set) => ({
  preference: 'system',
  setPreference: (preference) => {
    applyThemePreference(preference)
    set({ preference })
    try {
      localStorage.setItem(storageKey, preference)
    } catch {
      return
    }
  },
}))

window.addEventListener('storage', (event) => {
  if (event.key !== storageKey && event.key !== null) return
  const preference = isThemePreference(event.newValue) ? event.newValue : 'system'
  applyThemePreference(preference)
  useTheme.setState({ preference })
})

export function initializeTheme() {
  const attribute = document.documentElement.dataset.theme ?? null
  const preference = isThemePreference(attribute) ? attribute : readThemePreference()
  applyThemePreference(preference)
  useTheme.setState({ preference })
}
