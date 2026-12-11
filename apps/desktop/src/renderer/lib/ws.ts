import type { components } from '../api/schema'

type WsCommand = components['schemas']['WsCommand']
type WsEvent = components['schemas']['WsEvent']

const MAX_ATTEMPTS = 8

export class WsClient {
  private ws: WebSocket | null = null
  private subscriptions = new Set<string>()
  private attempt = 0
  private closedByUser = false

  constructor(
    private url: () => string,
    private onEvent: (event: WsEvent) => void,
  ) {}

  connect() {
    this.closedByUser = false
    this.tryConnect()
  }

  close() {
    this.closedByUser = true
    this.ws?.close()
    this.ws = null
  }

  subscribe(channelId: string) {
    this.subscriptions.add(channelId)
    this.send({ type: 'subscribe', channel_id: channelId })
  }

  unsubscribe(channelId: string) {
    this.subscriptions.delete(channelId)
    this.send({ type: 'unsubscribe', channel_id: channelId })
  }

  send(command: WsCommand) {
    if (this.ws?.readyState === WebSocket.OPEN) {
      this.ws.send(JSON.stringify(command))
    }
  }

  private tryConnect() {
    if (this.closedByUser) return
    const ws = new WebSocket(this.url())
    this.ws = ws
    ws.onopen = () => {
      this.attempt = 0
      for (const channelId of this.subscriptions) {
        ws.send(JSON.stringify({ type: 'subscribe', channel_id: channelId } satisfies WsCommand))
      }
    }
    ws.onmessage = (msg) => {
      try {
        this.onEvent(JSON.parse(String(msg.data)) as WsEvent)
      } catch {
        return
      }
    }
    ws.onclose = () => {
      this.ws = null
      if (this.closedByUser) return
      this.attempt += 1
      if (this.attempt > MAX_ATTEMPTS) return
      const delay = Math.min(1000 * 2 ** (this.attempt - 1), 30_000)
      setTimeout(() => this.tryConnect(), delay)
    }
  }
}
