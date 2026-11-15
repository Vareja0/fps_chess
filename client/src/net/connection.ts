import type { ClientMessage, ServerMessage } from "./protocol";

/** Thin typed wrapper over a WebSocket to the game server; can reopen it. */
export class Connection {
  private ws!: WebSocket;
  private messageHandlers: ((msg: ServerMessage) => void)[] = [];
  private openHandlers: (() => void)[] = [];
  private closeHandlers: (() => void)[] = [];

  constructor(private url = defaultUrl()) {
    this.connect();
  }

  /** Open a fresh socket (the old one is closed). Handlers carry over. */
  reconnect(): void {
    this.ws.close();
    this.connect();
  }

  private connect(): void {
    const ws = new WebSocket(this.url);
    this.ws = ws;
    ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data as string) as ServerMessage;
      for (const h of this.messageHandlers) h(msg);
    });
    ws.addEventListener("open", () => this.openHandlers.forEach((h) => h()));
    ws.addEventListener("close", () => {
      // Only the current socket's close counts.
      if (ws === this.ws) this.closeHandlers.forEach((h) => h());
    });
  }

  onMessage(handler: (msg: ServerMessage) => void): void {
    this.messageHandlers.push(handler);
  }

  /** Runs on every socket open, including reconnects. */
  onOpen(handler: () => void): void {
    this.openHandlers.push(handler);
    if (this.ws.readyState === WebSocket.OPEN) handler();
  }

  onClose(handler: () => void): void {
    this.closeHandlers.push(handler);
  }

  get open(): boolean {
    return this.ws.readyState === WebSocket.OPEN;
  }

  send(msg: ClientMessage): void {
    if (this.open) this.ws.send(JSON.stringify(msg));
  }
}

function defaultUrl(): string {
  const env = import.meta.env.VITE_SERVER_WS_URL as string | undefined;
  if (env) return env;
  const proto = location.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${location.host}/ws`;
}
