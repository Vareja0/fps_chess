import type { ClientMessage, ServerMessage } from "./protocol";

/** Thin typed wrapper over a WebSocket to the game server. */
export class Connection {
  private ws: WebSocket;
  private handlers: ((msg: ServerMessage) => void)[] = [];

  constructor(url = defaultUrl()) {
    this.ws = new WebSocket(url);
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data as string) as ServerMessage;
      for (const h of this.handlers) h(msg);
    });
  }

  onMessage(handler: (msg: ServerMessage) => void): void {
    this.handlers.push(handler);
  }

  onOpen(handler: () => void): void {
    if (this.ws.readyState === WebSocket.OPEN) handler();
    else this.ws.addEventListener("open", handler, { once: true });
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
