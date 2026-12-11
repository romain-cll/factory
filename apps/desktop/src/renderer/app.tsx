import { createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import Shell from './components/layout'
import Agents from './screens/agents'
import ChannelView from './screens/channel-view'
import ChannelsIndex from './screens/channels'
import Home from './screens/home'
import Keys from './screens/keys'
import Login from './screens/login'
import Model from './screens/model'

const rootRoute = createRootRoute()
const loginRoute = createRoute({ getParentRoute: () => rootRoute, path: '/login', component: Login })
const layoutRoute = createRoute({ getParentRoute: () => rootRoute, id: '_layout', component: Shell })
const indexRoute = createRoute({ getParentRoute: () => layoutRoute, path: '/', component: Home })
const channelsRoute = createRoute({ getParentRoute: () => layoutRoute, path: '/channels', component: ChannelsIndex })
const channelRoute = createRoute({
  getParentRoute: () => layoutRoute,
  path: '/channels/$channelId',
  component: ChannelView,
})
const agentsRoute = createRoute({ getParentRoute: () => layoutRoute, path: '/agents', component: Agents })
const keysRoute = createRoute({ getParentRoute: () => layoutRoute, path: '/keys', component: Keys })
const modelRoute = createRoute({ getParentRoute: () => layoutRoute, path: '/model', component: Model })

const routeTree = rootRoute.addChildren([
  loginRoute,
  layoutRoute.addChildren([indexRoute, channelsRoute, channelRoute, agentsRoute, keysRoute, modelRoute]),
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
