import { createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import AppShell from './components/layout'
import Agents from './screens/agents'
import ChannelView from './screens/channel-view'
import ChannelsIndex from './screens/channels'
import Home from './screens/home'
import Keys from './screens/keys'
import Logs from './screens/logs'
import Login from './screens/login'
import Model from './screens/model'
import Otp from './screens/otp'
import Username from './screens/username'

const rootRoute = createRootRoute()
const loginRoute = createRoute({ getParentRoute: () => rootRoute, path: '/login', component: Login })
const otpRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/otp',
  validateSearch: (search: Record<string, unknown>): { email: string } => ({
    email: typeof search.email === 'string' ? search.email : '',
  }),
  component: Otp,
})
const usernameRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/username',
  component: Username,
})
const appRoute = createRoute({ getParentRoute: () => rootRoute, id: '_app', component: AppShell })

const indexRoute = createRoute({ getParentRoute: () => appRoute, path: '/', component: Home })
const channelsRoute = createRoute({
  getParentRoute: () => appRoute,
  path: '/channels',
  component: ChannelsIndex,
})
const channelRoute = createRoute({
  getParentRoute: () => appRoute,
  path: '/channels/$channelId',
  validateSearch: (search: Record<string, unknown>): { thread?: string; session?: string } => ({
    thread: typeof search.thread === 'string' ? search.thread : undefined,
    session: typeof search.session === 'string' ? search.session : undefined,
  }),
  component: ChannelView,
})
const agentsRoute = createRoute({ getParentRoute: () => appRoute, path: '/agents', component: Agents })
const logsRoute = createRoute({ getParentRoute: () => appRoute, path: '/logs', component: Logs })
const keysRoute = createRoute({ getParentRoute: () => appRoute, path: '/keys', component: Keys })
const modelRoute = createRoute({ getParentRoute: () => appRoute, path: '/model', component: Model })

const routeTree = rootRoute.addChildren([
  loginRoute,
  otpRoute,
  usernameRoute,
  appRoute.addChildren([
    indexRoute,
    channelsRoute,
    channelRoute,
    agentsRoute,
    logsRoute,
    keysRoute,
    modelRoute,
  ]),
])
const router = createRouter({ routeTree })

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router
  }
}

export default function App() {
  return <RouterProvider router={router} />
}
