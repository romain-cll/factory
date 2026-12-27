import { createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import AppLayout, { DefaultAppShell } from './components/layout'
import { WindowTitleBar } from './components/window-title-bar'
import Agents from './screens/agents'
import ChannelView from './screens/channel-view'
import ChannelsIndex from './screens/channels'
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
const appRoute = createRoute({ getParentRoute: () => rootRoute, id: '_app', component: AppLayout })
const defaultAppRoute = createRoute({
  getParentRoute: () => appRoute,
  id: '_default',
  component: DefaultAppShell,
})

const indexRoute = createRoute({ getParentRoute: () => defaultAppRoute, path: '/', component: ChannelsIndex })
const channelsRoute = createRoute({
  getParentRoute: () => defaultAppRoute,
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
const agentsRoute = createRoute({ getParentRoute: () => defaultAppRoute, path: '/agents', component: Agents })
const logsRoute = createRoute({ getParentRoute: () => defaultAppRoute, path: '/logs', component: Logs })
const keysRoute = createRoute({ getParentRoute: () => defaultAppRoute, path: '/keys', component: Keys })
const modelRoute = createRoute({ getParentRoute: () => defaultAppRoute, path: '/model', component: Model })

const routeTree = rootRoute.addChildren([
  loginRoute,
  otpRoute,
  usernameRoute,
  appRoute.addChildren([
    defaultAppRoute.addChildren([
      indexRoute,
      channelsRoute,
      agentsRoute,
      logsRoute,
      keysRoute,
      modelRoute,
    ]),
    channelRoute,
  ]),
])
const router = createRouter({ routeTree })

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router
  }
}

export default function App() {
  return (
    <>
      <WindowTitleBar />
      <RouterProvider router={router} />
    </>
  )
}
