import createClient from 'openapi-fetch'
import type { components, paths } from '../api/schema'

export class ApiError extends Error {
  constructor(
    readonly code: string,
    readonly detail: string,
  ) {
    super(detail)
    this.name = 'ApiError'
  }
}

const REFRESH_MARGIN_SECS = 120

type Result<T> = { data?: T; error?: unknown; response: Response }

export class ApiClient {
  private baseUrl: string
  private client: ReturnType<typeof createClient<paths>>
  accessToken: string | null = null
  onRefreshToken: ((refreshToken: string) => void) | null = null
  private refreshToken: string | null = null
  private tokenExp: number | null = null
  private refreshPromise: Promise<void> | null = null

  constructor(baseUrl: string = (import.meta.env.VITE_API_URL as string | undefined) ?? 'http://127.0.0.1:8080') {
    this.baseUrl = baseUrl.replace(/\/$/, '')
    this.client = createClient<paths>({ baseUrl: this.baseUrl })
    this.client.use({
      onRequest: async ({ request }) => {
        if (this.accessToken) {
          await this.ensureFreshToken()
          request.headers.set('authorization', `Bearer ${this.accessToken}`)
        }
        return request
      },
    })
  }

  setSession(accessToken: string, refreshToken: string) {
    this.accessToken = accessToken
    this.refreshToken = refreshToken
    this.tokenExp = decodeJwtExp(accessToken)
  }

  setRefreshToken(refreshToken: string) {
    this.refreshToken = refreshToken
  }

  hasSession() {
    return this.accessToken !== null
  }

  clearSession() {
    this.accessToken = null
    this.refreshToken = null
    this.tokenExp = null
  }

  async refresh(): Promise<void> {
    if (!this.refreshToken) throw new ApiError('auth.refresh_invalid', 'no refresh token')
    const res = await fetch(`${this.baseUrl}/api/v1/auth/refresh`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ refresh_token: this.refreshToken }),
    })
    const body = (await res.json()) as {
      access_token?: string
      refresh_token?: string
      error?: { code: string; detail: string }
    }
    if (!res.ok || !body.access_token || !body.refresh_token) {
      throw new ApiError(body.error?.code ?? 'http', body.error?.detail ?? res.statusText)
    }
    const rotated = body.refresh_token
    this.accessToken = body.access_token
    this.tokenExp = decodeJwtExp(body.access_token)
    this.refreshToken = rotated
    this.onRefreshToken?.(rotated)
  }

  private async ensureFreshToken(): Promise<void> {
    if (!this.accessToken) return
    const now = Math.floor(Date.now() / 1000)
    if (this.tokenExp !== null && this.tokenExp - REFRESH_MARGIN_SECS > now) return
    this.refreshPromise ??= this.refresh().finally(() => {
      this.refreshPromise = null
    })
    await this.refreshPromise
  }

  private async unwrap<T>(p: Promise<Result<T>>): Promise<T> {
    const { data, error, response } = await p
    if (error !== undefined || !response.ok || data === undefined) {
      const env = (error ?? {}) as { error?: { code?: string; detail?: string } }
      throw new ApiError(env.error?.code ?? 'http', env.error?.detail ?? response.statusText)
    }
    return data
  }

  private async unwrapEmpty(p: Promise<Result<unknown>>): Promise<void> {
    const { error, response } = await p
    if (error !== undefined || !response.ok) {
      const env = (error ?? {}) as { error?: { code?: string; detail?: string } }
      throw new ApiError(env.error?.code ?? 'http', env.error?.detail ?? response.statusText)
    }
  }

  health() {
    return this.unwrap(this.client.GET('/api/v1/health'))
  }

  requestCode(email: string) {
    return this.unwrap(this.client.POST('/api/v1/auth/request-code', { body: { email } }))
  }

  verifyCode(email: string, code: string, uniqueUsername?: string) {
    return this.unwrap(
      this.client.POST('/api/v1/auth/verify-code', {
        body: {
          email,
          code,
          unique_username: uniqueUsername ?? null,
          platform: 'desktop',
          public_key: crypto.randomUUID(),
          push_token: null,
        },
      }),
    )
  }

  usernameAvailable(username: string) {
    return this.unwrap(
      this.client.GET('/api/v1/auth/username-available', { params: { query: { username } } }),
    )
  }

  me() {
    return this.unwrap(this.client.GET('/api/v1/auth/me'))
  }

  listWorkspaces() {
    return this.unwrap(this.client.GET('/api/v1/workspaces'))
  }

  listChannels() {
    return this.unwrap(this.client.GET('/api/v1/channels'))
  }

  listMembers() {
    return this.unwrap(this.client.GET('/api/v1/members'))
  }

  createChannel(body: components['schemas']['CreateChannel']) {
    return this.unwrap(this.client.POST('/api/v1/channels', { body }))
  }

  renameChannel(channelId: string, body: components['schemas']['RenameChannel']) {
    return this.unwrap(
      this.client.PATCH('/api/v1/channels/{id}', { params: { path: { id: channelId } }, body }),
    )
  }

  deleteChannel(channelId: string) {
    return this.unwrapEmpty(
      this.client.DELETE('/api/v1/channels/{id}', { params: { path: { id: channelId } } }),
    )
  }

  listMessages(channelId: string) {
    return this.unwrap(this.client.GET('/api/v1/channels/{id}/messages', { params: { path: { id: channelId } } }))
  }

  postMessage(channelId: string, body: components['schemas']['CreateMessage']) {
    return this.unwrap(
      this.client.POST('/api/v1/channels/{id}/messages', { params: { path: { id: channelId } }, body }),
    )
  }

  getThread(rootId: string) {
    return this.unwrap(this.client.GET('/api/v1/threads/{id}', { params: { path: { id: rootId } } }))
  }

  listAgents(params?: { q?: string; limit?: number; signal?: AbortSignal }) {
    return this.unwrap(
      this.client.GET('/api/v1/agents', {
        params: { query: { q: params?.q, limit: params?.limit } },
        signal: params?.signal,
      }),
    )
  }

  createAgent(body: components['schemas']['CreateAgent']) {
    return this.unwrap(this.client.POST('/api/v1/agents', { body }))
  }

  updateAgent(agentId: string, body: components['schemas']['UpdateAgent']) {
    return this.unwrap(
      this.client.PATCH('/api/v1/agents/{id}', { params: { path: { id: agentId } }, body }),
    )
  }

  archiveAgent(agentId: string) {
    return this.unwrapEmpty(
      this.client.DELETE('/api/v1/agents/{id}', { params: { path: { id: agentId } } }),
    )
  }

  listSessions(threadRootId: string) {
    return this.unwrap(
      this.client.GET('/api/v1/sessions', { params: { query: { thread_root_id: threadRootId } } }),
    )
  }

  getSession(sessionId: string) {
    return this.unwrap(this.client.GET('/api/v1/sessions/{id}', { params: { path: { id: sessionId } } }))
  }

  postSessionInput(sessionId: string, body: components['schemas']['CreateSessionInput']) {
    return this.unwrap(
      this.client.POST('/api/v1/sessions/{id}/inputs', { params: { path: { id: sessionId } }, body }),
    )
  }

  postSessionAnswer(sessionId: string, body: components['schemas']['CreateSessionInput']) {
    return this.unwrap(
      this.client.POST('/api/v1/sessions/{id}/answers', { params: { path: { id: sessionId } }, body }),
    )
  }

  stopSession(sessionId: string) {
    return this.unwrap(
      this.client.POST('/api/v1/sessions/{id}/stop', { params: { path: { id: sessionId } } }),
    )
  }

  listEvents(params?: { category?: string; limit?: number; offset?: number }) {
    return this.unwrap(
      this.client.GET('/api/v1/events', {
        params: {
          query: { category: params?.category, limit: params?.limit, offset: params?.offset },
        },
      }),
    )
  }

  listSecrets() {
    return this.unwrap(this.client.GET('/api/v1/secrets'))
  }

  createSecret(body: components['schemas']['CreateSecret']) {
    return this.unwrap(this.client.POST('/api/v1/secrets', { body }))
  }

  deleteSecret(id: string) {
    return this.unwrapEmpty(this.client.DELETE('/api/v1/secrets/{id}', { params: { path: { id } } }))
  }

  listProviders() {
    return this.unwrap(this.client.GET('/api/v1/providers'))
  }

  listSettings(params?: { agent_id?: string }) {
    return this.unwrap(
      this.client.GET('/api/v1/settings', { params: { query: { agent_id: params?.agent_id } } }),
    )
  }

  putSetting(key: string, body: components['schemas']['PutSetting']) {
    return this.unwrap(
      this.client.PUT('/api/v1/settings/{key}', { params: { path: { key } }, body }),
    )
  }

  deleteSetting(key: string, params?: { agent_id?: string }) {
    return this.unwrapEmpty(
      this.client.DELETE('/api/v1/settings/{key}', {
        params: { path: { key }, query: { agent_id: params?.agent_id } },
      }),
    )
  }

  callModel(body: components['schemas']['ModelCallRequest']) {
    return this.unwrap(this.client.POST('/api/v1/model/call', { body }))
  }

  wsUrl(): string {
    const base = this.baseUrl.replace('http://', 'ws://').replace('https://', 'wss://')
    return `${base}/api/v1/ws?token=${this.accessToken ?? ''}`
  }
}

function decodeJwtExp(token: string): number | null {
  const part = token.split('.')[1]
  if (!part) return null
  try {
    const payload = JSON.parse(atob(part.replace(/-/g, '+').replace(/_/g, '/'))) as { exp?: number }
    return payload.exp ?? null
  } catch {
    return null
  }
}

export const api = new ApiClient()
