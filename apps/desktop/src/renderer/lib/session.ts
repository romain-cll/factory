import { create } from 'zustand'
import { ApiError, api } from './api'

interface SessionState {
  ready: boolean
  authenticated: boolean
  setSession: (accessToken: string, refreshToken: string) => void
  restore: () => Promise<void>
  logout: () => void
}

api.onRefreshToken = (refreshToken) => {
  void window.secrets?.set('refresh_token', refreshToken)
}

export const useSession = create<SessionState>((set) => ({
  ready: false,
  authenticated: false,
  setSession: (accessToken, refreshToken) => {
    api.setSession(accessToken, refreshToken)
    void window.secrets?.set('refresh_token', refreshToken)
    set({ ready: true, authenticated: true })
  },
  restore: async () => {
    const refreshToken = (await window.secrets?.get('refresh_token')) ?? null
    let authenticated = false
    if (refreshToken) {
      try {
        api.setRefreshToken(refreshToken)
        await api.refresh()
        authenticated = true
      } catch (e) {
        api.clearSession()
        if (e instanceof ApiError && e.code === 'auth.refresh_invalid') {
          void window.secrets?.delete('refresh_token')
        }
      }
    }
    set({ ready: true, authenticated })
  },
  logout: () => {
    api.clearSession()
    void window.secrets?.delete('refresh_token')
    set({ ready: true, authenticated: false })
  },
}))
