import { create } from 'zustand'
import { api } from './api'

interface SessionState {
  ready: boolean
  setSession: (accessToken: string, refreshToken: string) => void
  restore: () => Promise<void>
  logout: () => void
}

export const useSession = create<SessionState>((set) => ({
  ready: false,
  setSession: (accessToken, refreshToken) => {
    api.setSession(accessToken, refreshToken)
    void window.secrets?.set('refresh_token', refreshToken)
    set({ ready: true })
  },
  restore: async () => {
    const refreshToken = (await window.secrets?.get('refresh_token')) ?? null
    if (refreshToken) {
      try {
        api.setRefreshToken(refreshToken)
        await api.refresh()
      } catch {
        api.clearSession()
      }
    }
    set({ ready: true })
  },
  logout: () => {
    api.clearSession()
    void window.secrets?.delete('refresh_token')
    set({ ready: true })
  },
}))
