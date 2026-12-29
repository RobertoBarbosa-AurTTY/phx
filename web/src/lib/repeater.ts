// The web twin of src/lib/repeater.ts (the web tsconfig cannot reach the engine). Keep the two in step:
// the scope lock is a security control, so a change here must land in src/lib/repeater.ts too.

/**
 * The Repeater engine of the security workbench: send one HTTP request to an authorized target and
 * capture the raw response, so the user can craft a payload, send it and SEE the proof (a reflected
 * script, an error, another user's data) with their own hands.
 *
 * Safety is the whole point here. A request is sent only when its host is in scope: loopback is always
 * allowed (you test a local copy), and any other host must be BOTH listed by the user AND marked as
 * authorized (they confirmed written authorization). Nothing else is ever sent. This is phx's
 * "scope locked by the network" promise at the request layer; the UI must not offer a way around it.
 */
export interface Scope {
  /** Hosts the user authorized: "host" or "host:port". Loopback needs no entry. */
  targets: string[];
  /** The user confirmed written authorization for the non-loopback targets above. */
  authorized: boolean;
}

export interface HttpRequest {
  method: string;
  url: string;
  /** Header lines as the user wrote them; Host comes from the URL if absent. */
  headers: Record<string, string>;
  body?: string;
}

export interface HttpResponse {
  status: number;
  statusText: string;
  headers: Record<string, string>;
  body: string;
  /** True when the body was longer than the cap and was cut. */
  truncated: boolean;
  ms: number;
  bytes: number;
}

const LOOPBACK = new Set(["localhost", "127.0.0.1", "0.0.0.0", "::1", "[::1]"]);
const BODY_CAP = 512 * 1024;

export const isLoopback = (host: string) => LOOPBACK.has(host.toLowerCase());

/** "host:port" of a URL, with the default port filled in from the scheme. */
export function hostPort(u: URL): string {
  const port = u.port || (u.protocol === "https:" ? "443" : "80");
  return `${u.hostname.toLowerCase()}:${port}`;
}

/**
 * Decides whether this request may be sent. Loopback is always in scope; every other host must be
 * listed in `targets` (by host or host:port) and the scope must be `authorized`. Never throws.
 */
export function inScope(rawUrl: string, scope: Scope): { ok: true; url: URL } | { ok: false; reason: string } {
  let url: URL;
  try {
    url = new URL(rawUrl);
  } catch {
    return { ok: false, reason: "The URL is not valid." };
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    return { ok: false, reason: `Only http and https are sent, not ${url.protocol.replace(":", "")}.` };
  }
  const host = url.hostname.toLowerCase();
  if (isLoopback(host)) return { ok: true, url };

  const hp = hostPort(url);
  const listed = scope.targets.some((t) => {
    const want = t.trim().toLowerCase();
    return want === host || want === hp;
  });
  if (!listed) return { ok: false, reason: `${hp} is not in scope. Add it to the scope first.` };
  if (!scope.authorized) {
    return { ok: false, reason: `${hp} is outside loopback: turn the scope to "authorized" only with the owner's written authorization.` };
  }
  return { ok: true, url };
}

/**
 * Sends the request if it is in scope, and returns the raw response. Refuses (throws) when it is not:
 * the caller shows the reason and sends nothing. Redirects are not followed, so what you see is the
 * exact response of the exact request.
 */
export async function send(
  req: HttpRequest,
  scope: Scope,
  opts: { timeoutMs?: number; fetchImpl?: (input: string, init?: RequestInit) => Promise<Response> } = {},
): Promise<HttpResponse> {
  const check = inScope(req.url, scope);
  if (!check.ok) throw new Error(`Out of scope: ${check.reason}`);

  const doFetch = opts.fetchImpl ?? fetch;
  const headers = new Headers();
  for (const [k, v] of Object.entries(req.headers)) if (k.toLowerCase() !== "host") headers.set(k, v);

  const started = Date.now();
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), opts.timeoutMs ?? 15000);
  try {
    const res = await doFetch(check.url.href, {
      method: req.method.toUpperCase(),
      headers,
      body: req.body && req.method.toUpperCase() !== "GET" && req.method.toUpperCase() !== "HEAD" ? req.body : undefined,
      redirect: "manual",
      signal: ctrl.signal,
    });
    const full = await res.text();
    const bytes = Buffer.byteLength(full);
    const truncated = bytes > BODY_CAP;
    return {
      status: res.status,
      statusText: res.statusText,
      headers: Object.fromEntries(res.headers.entries()),
      body: truncated ? full.slice(0, BODY_CAP) : full,
      truncated,
      ms: Date.now() - started,
      bytes,
    };
  } finally {
    clearTimeout(timer);
  }
}

export interface Reflection {
  /** The payload came back exactly as sent: the response did not escape it. */
  rawReflected: boolean;
  /** It came back HTML-escaped: reflected, but neutralized. */
  escapedReflected: boolean;
}

const htmlEscape = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");

/**
 * Looks for a payload in a response body, the core of the XSS/injection verdict: raw and unescaped is
 * a real reflection to confirm; escaped means the app neutralized it. A lead, never a verdict on its own.
 */
export function reflects(payload: string, body: string): Reflection {
  const p = payload.trim();
  if (p.length < 3) return { rawReflected: false, escapedReflected: false };
  const rawReflected = body.includes(p);
  const escaped = htmlEscape(p);
  return { rawReflected, escapedReflected: !rawReflected && escaped !== p && body.includes(escaped) };
}
