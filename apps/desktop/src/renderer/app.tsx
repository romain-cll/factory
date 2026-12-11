import { createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import Agents from './screens/agents'
import ChannelView from './screens/channel-view'
import ChannelsIndex from './screens/channels'
import Home from './screens/home'
import Keys from './screens/keys'
import Login from './screens/login'
import Model from './screens/model'
import Otp from './screens/otp'

const rootRoute = createRootRoute()
const loginRoute = createRoute({ getParentRoute: () => rootRoute, path: '/login', component: Login })
const indexRoute = createRoute({ getParentRoute: () => rootRoute, path: '/', component: Home })
const channelsRoute = createRoute({ getParentRoute: () => rootRoute, path: '/channels', component: ChannelsIndex })
const channelRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/channels/$channelId',
  component: ChannelView,
})
const agentsRoute = createRoute({ getParentRoute: () => rootRoute, path: '/agents', component: Agents })
const keysRoute = createRoute({ getParentRoute: () => rootRoute, path: '/keys', component: Keys })
const modelRoute = createRoute({ getParentRoute: () => rootRoute, path: '/model', component: Model })
const otpRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/otp',
  validateSearch: (search: Record<string, unknown>): { email: string } => ({
    email: typeof search.email === 'string' ? search.email : '',
  }),
  component: Otp,
})

const routeTree = rootRoute.addChildren([
  loginRoute,
  otpRoute,
  indexRoute,
  channelsRoute,
  channelRoute,
  agentsRoute,
  keysRoute,
  modelRoute,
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
