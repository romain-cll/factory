import type { Agent } from '../bindings/Agent'
import type { Channel } from '../bindings/Channel'
import type { ChatResponse } from '../bindings/ChatResponse'
import type { CreateAgent } from '../bindings/CreateAgent'
import type { CreateChannel } from '../bindings/CreateChannel'
import type { CreateMessage } from '../bindings/CreateMessage'
import type { CreateRun } from '../bindings/CreateRun'
import type { CreateSecret } from '../bindings/CreateSecret'
import type { HealthResponse } from '../bindings/HealthResponse'
import type { Message } from '../bindings/Message'
import type { ModelCallRequest } from '../bindings/ModelCallRequest'
import type { ProviderInfo } from '../bindings/ProviderInfo'
import type { RefreshResponse } from '../bindings/RefreshResponse'
import type { RequestCodeResponse } from '../bindings/RequestCodeResponse'
import type { Run } from '../bindings/Run'
import type { RunResponse } from '../bindings/RunResponse'
import type { SecretMeta } from '../bindings/SecretMeta'
import type { UsernameAvailability } from '../bindings/UsernameAvailability'
import type { VerifyCodeResponse } from '../bindings/VerifyCodeResponse'

export class ApiError extends Error {
  constructor(
    readonly code: string,
    readonly detail: string,
  ) {
    super(detail)
    this.name = 'ApiError'
  }
}

interface ErrorEnvelope {
  error: { code: string; detail: string }
}

const REFRESH_MARGIN_SECS = 120

interface RequestOptions {
  method?: string
  body?: unknown
  auth?: boolean
}

export class ApiClient {
  private baseUrl: string
  accessToken: string | null = null
  private refreshToken: string | null = null
  private tokenExp: number | null = null
  private refreshPromise: Promise<void> | null = null

  constructor(baseUrl: string = (import.meta.env.VITE_API_URL as string | undefined) ?? 'http://127.0.0.1:8080') {
    this.baseUrl = baseUrl.replace(/\/$/, '')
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
    const res = await this.request<RefreshResponse>('/auth/refresh', { body: { refresh_token: this.refreshToken } })
    this.accessToken = res.access_token
    this.tokenExp = decodeJwtExp(res.access_token)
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

  async request<T>(path: string, opts: RequestOptions = {}): Promise<T> {
    const method = opts.method ?? (opts.body === undefined ? 'GET' : 'POST')
    if (opts.auth) await this.ensureFreshToken()
    const headers: Record<string, string> = { 'content-type': 'application/json' }
    if (opts.auth && this.accessToken) headers.authorization = `Bearer ${this.accessToken}`
    const res = await fetch(`${this.baseUrl}/api/v1${path}`, {
      method,
      headers,
      body: opts.body === undefined ? undefined : JSON.stringify(opts.body),
    })
    if (res.status === 204) return undefined as T
    if (!res.ok) {
      const env = (await res.json().catch(() => null)) as ErrorEnvelope | null
      throw new ApiError(env?.error?.code ?? 'http', env?.error?.detail ?? res.statusText)
    }
    return (await res.json()) as T
  }

  health() {
    return this.request<HealthResponse>('/health')
  }

  requestCode(email: string) {
    return this.request<RequestCodeResponse>('/auth/request-code', { body: { email } })
  }

  verifyCode(email: string, code: string, uniqueUsername?: string) {
    return this.request<VerifyCodeResponse>('/auth/verify-code', {
      body: {
        email,
        code,
        unique_username: uniqueUsername ?? null,
        platform: 'desktop',
        public_key: crypto.randomUUID(),
        push_token: null,
      },
    })
  }

  usernameAvailable(username: string) {
    return this.request<UsernameAvailability>(`/auth/username-available?username=${encodeURIComponent(username)}`)
  }

  listChannels() {
    return this.request<Channel[]>('/channels', { auth: true })
  }

  createChannel(body: CreateChannel) {
    return this.request<Channel>('/channels', { body, auth: true })
  }

  listMessages(channelId: string) {
    return this.request<Message[]>(`/channels/${channelId}/messages`, { auth: true })
  }

  postMessage(channelId: string, body: CreateMessage) {
    return this.request<Message>(`/channels/${channelId}/messages`, { body, auth: true })
  }

  listAgents() {
    return this.request<Agent[]>('/agents', { auth: true })
  }

  createAgent(body: CreateAgent) {
    return this.request<Agent>('/agents', { body, auth: true })
  }

  createRun(agentId: string, body: CreateRun) {
    return this.request<RunResponse>(`/agents/${agentId}/runs`, { body, auth: true })
  }

  listRuns() {
    return this.request<Run[]>('/runs', { auth: true })
  }

  listSecrets() {
    return this.request<SecretMeta[]>('/secrets', { auth: true })
  }

  createSecret(body: CreateSecret) {
    return this.request<SecretMeta>('/secrets', { body, auth: true })
  }

  deleteSecret(id: string) {
    return this.request<void>(`/secrets/${id}`, { method: 'DELETE', auth: true })
  }

  listProviders() {
    return this.request<ProviderInfo[]>('/providers', { auth: true })
  }

  callModel(body: ModelCallRequest) {
    return this.request<ChatResponse>('/model/call', { body, auth: true })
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
