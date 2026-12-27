import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import './lib/i18n'
import { useSession } from './lib/session'
import { initializeTheme } from './lib/theme'
import App from './app'
import './index.css'

document.documentElement.dataset.platform = window.platform ?? 'web'

initializeTheme()

const queryClient = new QueryClient()

const rootEl = document.getElementById('root')
if (!rootEl) throw new Error('missing root element')

createRoot(rootEl).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
)

void useSession.getState().restore()
