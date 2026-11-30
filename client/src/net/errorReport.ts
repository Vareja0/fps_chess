// **Client error report**s (plan observability D5): uncaught errors and
// rejections, trimmed and sent to `POST /api/client-errors`. Nothing that
// identifies the player: no user agent, name, account or query string.
// The body mirrors `Report` in `server/src/gateway/client_errors.rs` by hand.

export interface ReportBody {
  kind: "error" | "rejection";
  message: string;
  stack: string;
  build: string;
  path: string;
}

/** What a `window` `error` event carries that we use. */
export interface ErrorLike {
  message: string;
  error: unknown;
}

/** What an `unhandledrejection` event carries that we use. */
export interface RejectionLike {
  reason: unknown;
}

const MESSAGE_MAX = 500;
const STACK_LINES = 20;
const STACK_MAX = 4000;
/** Reports a page load sends at most. */
const PER_PAGE = 5;

/** The build id baked in at build time (D7), `dev` without one. */
export function buildId(env: { VITE_BUILD_ID?: string }): string {
  return env.VITE_BUILD_ID || "dev";
}

function stackOf(error: unknown): string {
  const stack = error instanceof Error && typeof error.stack === "string" ? error.stack : "";
  return stack.split("\n").slice(0, STACK_LINES).join("\n").slice(0, STACK_MAX);
}

export class ErrorReporter {
  private sent = 0;
  private seen = new Set<string>();

  constructor(
    private readonly post: (body: ReportBody) => Promise<unknown>,
    private readonly build: string,
    private readonly path: () => string,
  ) {}

  onError(event: ErrorLike): void {
    const message = event.error instanceof Error ? event.error.message : event.message;
    this.send("error", message, stackOf(event.error));
  }

  onRejection(event: RejectionLike): void {
    const reason = event.reason;
    const message = reason instanceof Error ? reason.message : String(reason);
    this.send("rejection", message, stackOf(reason));
  }

  /** At most `PER_PAGE` a page load, each message once; never throws. */
  private send(kind: ReportBody["kind"], rawMessage: string, stack: string): void {
    const message = String(rawMessage).slice(0, MESSAGE_MAX);
    if (this.sent >= PER_PAGE || this.seen.has(message)) return;
    this.sent++;
    this.seen.add(message);
    try {
      // A failed post is dropped: reporting it could loop.
      this.post({ kind, message, stack, build: this.build, path: this.path() }).catch(() => {});
    } catch {
      // No fetch, or it threw at once: nothing to do.
    }
  }
}

/** Report uncaught errors on this page (D5). */
export function installErrorReporting(win: Window): void {
  const reporter = new ErrorReporter(
    (body) =>
      fetch("/api/client-errors", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
        keepalive: true,
      }),
    buildId(import.meta.env),
    () => win.location.pathname,
  );
  win.addEventListener("error", (e) => reporter.onError(e));
  win.addEventListener("unhandledrejection", (e) => reporter.onRejection(e));
}
