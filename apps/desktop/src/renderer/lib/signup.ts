import { create } from 'zustand'

interface SignupState {
  pending: { email: string; code: string } | null
  start: (email: string, code: string) => void
  clear: () => void
}

export const useSignup = create<SignupState>((set) => ({
  pending: null,
  start: (email, code) => set({ pending: { email, code } }),
  clear: () => set({ pending: null }),
}))
