/**
 * The spider. Before the attacker can hit a site "everywhere", it has to KNOW the site: every page it can
 * reach, every link, and every form with its fields. This walks the target from a seed URL, same-origin
 * only, bounded by a page budget and a depth, and hands back the attack surface — the list of endpoints
 * with their parameters (query and form body), ready for the probes to attack one by one.
 *
 * It parses HTML by regex, not a real browser: it will miss links that only appear after JavaScript runs.
 * That is an honest limit, noted in the result, not hidden. Everything goes through the injected sender,
 * so the scope lock in attack.ts/repeater.ts still decides what may actually be requested.
 */
import type { Exchange, Sender } from "./attack.js";

export interface Endpoint {
  method: "GET" | "POST";
  /** Pathname only, e.g. /search. The query lives in `query`, so a probe can rewrite one parameter. */
  path: string;
  /** Query parameters and the values seen, kept so a probe can send an honest baseline. */
  query: Record<string, string>;
  /** Form fields for a POST (and for a GET form, these become query). Absent for a plain link. */
  body?: Record<string, string>;
  /** Names of `<input type=file>` fields in the form — an upload the attacker can test. */
  files?: string[];
  /** How it was found: the seed URL, a link with a query, or a form. */
  from: "seed" | "link" | "form";
}

export interface Surface {
  /** Distinct endpoints worth attacking (those that take a parameter), plus the seed. */
  endpoints: Endpoint[];
  /** Pages actually fetched. */
  pages: number;
  /** URLs seen in links (fetched or not). */
  seen: number;
  /** Honest limits hit, e.g. the page budget. */
  notes: string[];
}

export interface CrawlOpts {
  maxPages?: number;
  maxDepth?: number;
  /** Session headers to crawl WITH (e.g. a logged-in Cookie), so the spider sees what that account sees. */
  headers?: Record<string, string>;
}

const DEFAULT_PAGES = 40;
const DEFAULT_DEPTH = 3;
const MAX_FIELDS = 25;

const SAME = (origin: string) => ({ Origin: origin, "Sec-Fetch-Site": "same-origin", "User-Agent": "phx-attacker" });

const isHtml = (ex: Exchange): boolean => /text\/html/i.test(ex.resHeaders["content-type"] ?? "") || /<html|<!doctype|<body|<form/i.test(ex.resBody);

/** A stable signature so the same endpoint (same shape, any values) is kept once. */
function sig(ep: Endpoint): string {
  const q = Object.keys(ep.query).sort().join(",");
  const b = ep.body ? Object.keys(ep.body).sort().join(",") : "";
  return `${ep.method} ${ep.path}?${q}#${b}`;
}

/** The query parameters of a URL as a plain object (first value wins). */
function queryObj(u: URL): Record<string, string> {
  const o: Record<string, string> = {};
  for (const [k, v] of u.searchParams) if (!(k in o)) o[k] = v;
  return o;
}

const LINK = /(?:href|src|action)\s*=\s*["']([^"'#][^"']*)["']/gi;
const FORM = /<form\b([^>]*)>([\s\S]*?)<\/form>/gi;
const ATTR = (name: string, tag: string): string | undefined => new RegExp(`\\b${name}\\s*=\\s*["']([^"']*)["']`, "i").exec(tag)?.[1];
const FIELD = /<(?:input|textarea|select)\b([^>]*)>/gi;

/** Pull the links and forms out of one page, resolved against its URL. */
function parse(html: string, pageUrl: string, origin: string): { links: string[]; forms: Endpoint[] } {
  const links: string[] = [];
  for (const m of html.matchAll(LINK)) {
    const raw = m[1]!.trim();
    if (/^(mailto:|tel:|javascript:|data:)/i.test(raw)) continue;
    try {
      const u = new URL(raw, pageUrl);
      if (u.origin === origin && /^https?:$/.test(u.protocol)) links.push(u.href);
    } catch {
      /* skip a malformed href */
    }
  }
  const forms: Endpoint[] = [];
  for (const m of html.matchAll(FORM)) {
    const tag = m[1] ?? "";
    const inner = m[2] ?? "";
    const method = (ATTR("method", tag) ?? "GET").toUpperCase() === "POST" ? "POST" : "GET";
    let action: URL;
    try {
      action = new URL(ATTR("action", tag) || pageUrl, pageUrl);
    } catch {
      continue;
    }
    if (action.origin !== origin) continue;
    const fields: Record<string, string> = {};
    const files: string[] = [];
    let n = 0;
    for (const f of inner.matchAll(FIELD)) {
      const name = ATTR("name", f[1] ?? "");
      if (!name || name in fields || files.includes(name)) continue;
      if (/\btype\s*=\s*["']?file\b/i.test(f[1] ?? "")) files.push(name);
      else fields[name] = ATTR("value", f[1] ?? "") ?? "1";
      if (++n >= MAX_FIELDS) break;
    }
    if (method === "POST") forms.push({ method, path: action.pathname, query: queryObj(action), body: fields, ...(files.length ? { files } : {}), from: "form" });
    else forms.push({ method: "GET", path: action.pathname, query: { ...queryObj(action), ...fields }, from: "form" });
  }
  return { links, forms };
}

/**
 * Walk the site from `seed` and return its attack surface. Breadth-first, same-origin, deduped by shape so
 * it does not loop, and capped by a page budget. Only endpoints that take a parameter (plus the seed) are
 * returned — a static page is nothing for a parameter probe to attack.
 */
export async function crawl(seed: string, send: Sender, opts: CrawlOpts = {}): Promise<Surface> {
  const maxPages = opts.maxPages ?? DEFAULT_PAGES;
  const maxDepth = opts.maxDepth ?? DEFAULT_DEPTH;
  const origin = new URL(seed).origin;
  const headers = () => ({ ...SAME(origin), ...opts.headers });
  const notes: string[] = [];

  const queue: { url: string; depth: number }[] = [{ url: seed, depth: 0 }];
  const visited = new Set<string>();
  const seen = new Set<string>([seed]);
  const endpoints = new Map<string, Endpoint>();

  // The seed itself is an endpoint if it carries a query.
  const seedU = new URL(seed);
  if (seedU.searchParams.toString()) {
    const ep: Endpoint = { method: "GET", path: seedU.pathname, query: queryObj(seedU), from: "seed" };
    endpoints.set(sig(ep), ep);
  }

  let pages = 0;
  while (queue.length && pages < maxPages) {
    const { url, depth } = queue.shift()!;
    const key = new URL(url).pathname + new URL(url).search;
    if (visited.has(key)) continue;
    visited.add(key);

    const ex = await send({ method: "GET", path: new URL(url).pathname + new URL(url).search, headers: headers() });
    pages++;
    if (ex.status === 0 || !isHtml(ex)) continue;

    const { links, forms } = parse(ex.resBody, url, origin);
    for (const f of forms) endpoints.set(sig(f), f);
    for (const href of links) {
      seen.add(href);
      const u = new URL(href);
      if (u.searchParams.toString()) {
        const ep: Endpoint = { method: "GET", path: u.pathname, query: queryObj(u), from: "link" };
        endpoints.set(sig(ep), ep);
      }
      const nextKey = u.pathname + u.search;
      if (!visited.has(nextKey) && depth + 1 <= maxDepth) queue.push({ url: u.href, depth: depth + 1 });
    }
  }
  if (pages >= maxPages && queue.length) notes.push(`stopped at the ${maxPages}-page budget; ${queue.length} more URL(s) were waiting`);
  notes.push("links that appear only after JavaScript runs are not seen (no browser).");

  return { endpoints: [...endpoints.values()], pages, seen: seen.size, notes };
}
