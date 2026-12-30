/**
 * The architecture of a project, in its docs/: architecture.json is what the page draws and edits; the text made from it,
 * architecture.generated.md, is what the agents read. screens.json holds the screens, opened in the studio.
 */
export const FILES = { architecture: "architecture.json", screens: "screens.json" } as const;
export const GENERATED = "architecture.generated.md";
export type FileName = keyof typeof FILES;
export const isFile = (name: unknown): name is FileName => typeof name === "string" && Object.hasOwn(FILES, name);

/**
 * A tab's folder ("~/x" or an absolute path), expanded and normalized: ~ becomes home, and . and .. are
 * resolved so no "../" can escape later. Returns the absolute path, or undefined when it is not absolute
 * or tries to climb above the root. Pure string work (no disk). WHICH folders may be read is decided by
 * the caller against the open tabs (read-architecture.ts); this only cleans the path.
 */
export function resolveTabPath(cwd: string, home: string): string | undefined {
  const raw = cwd === "~" ? home : cwd.startsWith("~/") ? `${home}/${cwd.slice(2)}` : cwd;
  if (!raw.startsWith("/")) return undefined; // absolute paths only
  const parts: string[] = [];
  for (const seg of raw.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") {
      if (!parts.length) return undefined; // climbing above the root
      parts.pop();
      continue;
    }
    parts.push(seg);
  }
  return `/${parts.join("/")}`;
}
/** `mtime` 0: it does not exist yet. */
export type Files = Record<FileName, { text: string; mtime: number }>;

export interface Field {
  key: string;
  label: string;
  /** What is offered; anything else can be typed, unless `many`. */
  options: string[];
  /** Several at once. */
  many?: boolean;
  /** Left empty, it is a question for the user. The others are only left out. */
  needed?: boolean;
}

const LANGUAGE: Field = { key: "language", label: "Language", options: ["TypeScript", "JavaScript", "Python", "Go", "Java", "C#", "PHP", "Rust"], needed: true };
const PATTERN: Field = { key: "architecture", label: "Architecture", options: ["MVC", "Layered", "Clean Architecture", "Hexagonal", "Feature folders", "Modular monolith"], needed: true };
const ROUTING: Field = { key: "routing", label: "Routing", options: ["File-based: each folder is an endpoint", "Controllers with decorators", "Explicit router"], needed: true };
const TESTS: Field = { key: "tests", label: "Tests", options: ["Unit", "Integration", "E2E"], many: true, needed: true };
const AUTH: Field = { key: "auth", label: "Sign-in", options: ["None", "Session cookie", "JWT", "OAuth", "API key"], needed: true };

export const KINDS = {
  web: { label: "Web app", fields: [LANGUAGE, { key: "framework", label: "Framework", options: ["Next.js", "React", "Remix", "Nuxt", "SvelteKit", "Angular", "Laravel", "Django"], needed: true }, PATTERN, ROUTING, AUTH, TESTS] },
  api: { label: "API", fields: [LANGUAGE, { key: "framework", label: "Framework", options: ["Express", "Fastify", "NestJS", "Hono", "FastAPI", "Spring Boot", "Gin"], needed: true }, PATTERN, ROUTING, { key: "style", label: "Style", options: ["REST", "GraphQL", "tRPC", "gRPC"], needed: true }, AUTH, TESTS] },
  worker: { label: "Worker", fields: [LANGUAGE, { key: "trigger", label: "Runs when", options: ["A message arrives in the queue", "On a schedule", "An event happens"], needed: true }, { key: "retries", label: "When it fails", options: ["Try again with a growing wait", "Try again 3 times, then set it aside", "Do not try again"], needed: true }, TESTS] },
  database: { label: "Database", fields: [{ key: "engine", label: "Engine", options: ["MySQL", "PostgreSQL", "SQLite", "MariaDB", "MongoDB"], needed: true }, { key: "scaling", label: "Scaling", options: ["Vertical: a bigger server", "Horizontal: read replicas", "Horizontal: sharding"], needed: true }, { key: "access", label: "Access from the code", options: ["Prisma", "Drizzle", "TypeORM", "SQL by hand"], needed: true }, { key: "migrations", label: "Migrations", options: ["Made by the ORM", "SQL files"] }, { key: "backups", label: "Backups", options: ["Every day", "Continuous, to any point in time"], needed: true }] },
  queue: { label: "Queue", fields: [{ key: "engine", label: "Engine", options: ["Redis", "RabbitMQ", "Amazon SQS", "Kafka"], needed: true }, { key: "failed", label: "Messages that keep failing", options: ["Go to a dead-letter queue", "Are dropped"], needed: true }] },
  cache: { label: "Cache", fields: [{ key: "engine", label: "Engine", options: ["Redis", "Memcached", "In memory"], needed: true }, { key: "expiry", label: "Expires", options: ["After a time", "When the data changes"], needed: true }] },
  storage: { label: "File storage", fields: [{ key: "provider", label: "Provider", options: ["Amazon S3", "Cloudflare R2", "MinIO", "Local disk"], needed: true }, { key: "access", label: "Who can open the files", options: ["Anyone with the link", "Signed links that expire", "Only the server"], needed: true }] },
  service: { label: "Outside service", fields: [{ key: "provider", label: "Provider", options: ["Stripe", "WhatsApp", "Resend", "Twilio", "OpenAI", "Anthropic"], needed: true }, { key: "down", label: "When it is down", options: ["Keep it and try again later", "Tell the user", "Go on without it"], needed: true }] },
  frontend: { label: "Frontend", fields: [{ key: "framework", label: "Framework", options: ["React", "Vue", "Svelte", "Angular", "Solid", "Astro", "Next.js", "Nuxt"], needed: true }, { key: "rendering", label: "Rendering", options: ["SPA (client only)", "SSR", "Static (SSG)", "Streaming / ISR"], needed: true }, { key: "styling", label: "Styling", options: ["Tailwind", "CSS Modules", "styled-components", "Vanilla CSS", "A UI kit"] }, { key: "state", label: "State & data", options: ["TanStack Query", "Redux", "Zustand", "Context", "Signals"] }] },
  mobile: { label: "Mobile app", fields: [{ key: "platform", label: "Platform", options: ["iOS", "Android", "Both"], needed: true }, { key: "framework", label: "Framework", options: ["React Native", "Expo", "Flutter", "Swift (native)", "Kotlin (native)"], needed: true }, { key: "distribution", label: "Distribution", options: ["App Store", "Play Store", "TestFlight / internal", "Enterprise"], many: true }, { key: "offline", label: "Offline", options: ["Works offline, syncs later", "Online only"] }] },
  gateway: { label: "API gateway", fields: [{ key: "engine", label: "Engine", options: ["Nginx", "Traefik", "Caddy", "Kong", "AWS API Gateway", "Cloudflare"], needed: true }, { key: "does", label: "Handles", options: ["Routing", "Rate limiting", "Authentication", "TLS termination", "Caching"], many: true, needed: true }] },
  balancer: { label: "Load balancer", fields: [{ key: "engine", label: "Engine", options: ["Nginx", "HAProxy", "AWS ELB/ALB", "Cloudflare", "Google Cloud LB"], needed: true }, { key: "algorithm", label: "Spreads load by", options: ["Round robin", "Least connections", "IP hash"], needed: true }, { key: "health", label: "Health checks", options: ["Yes", "No"] }] },
  cdn: { label: "CDN", fields: [{ key: "provider", label: "Provider", options: ["Cloudflare", "CloudFront", "Fastly", "Akamai", "Bunny"], needed: true }, { key: "serves", label: "Serves", options: ["Static assets", "Images", "Video", "Cached API responses"], many: true, needed: true }] },
  auth: { label: "Authentication", fields: [{ key: "provider", label: "Provider", options: ["Auth0", "Clerk", "Firebase Auth", "AWS Cognito", "Keycloak", "Supabase Auth", "Built in house"], needed: true }, { key: "methods", label: "Ways to sign in", options: ["Email & password", "OAuth (Google, GitHub…)", "Magic link", "Passkeys", "SSO / SAML", "Phone / OTP"], many: true, needed: true }, { key: "sessions", label: "Sessions", options: ["JWT", "Session cookie", "Refresh tokens"], needed: true }] },
  realtime: { label: "Realtime", fields: [{ key: "engine", label: "Engine", options: ["WebSocket", "Socket.IO", "Server-Sent Events", "Pusher", "Ably", "Supabase Realtime"], needed: true }, { key: "for", label: "Used for", options: ["Chat / messaging", "Live notifications", "Live updates", "Presence", "Collaboration"], many: true, needed: true }] },
  search: { label: "Search", fields: [{ key: "engine", label: "Engine", options: ["Elasticsearch", "OpenSearch", "Algolia", "Meilisearch", "Typesense", "Postgres full-text"], needed: true }, { key: "updates", label: "Index updates", options: ["On every write", "In batches", "On a schedule"], needed: true }] },
  scheduler: { label: "Scheduler", fields: [{ key: "engine", label: "Engine", options: ["Cron", "BullMQ", "Temporal", "Airflow", "Cloud scheduler"], needed: true }, { key: "runs", label: "Jobs run", options: ["In a dedicated worker", "In the app process"], needed: true }] },
  email: { label: "Email", fields: [{ key: "provider", label: "Provider", options: ["Resend", "SendGrid", "Postmark", "AWS SES", "Mailgun"], needed: true }, { key: "sends", label: "Sends", options: ["Transactional", "Marketing / campaigns", "Digests"], many: true, needed: true }] },
  observability: { label: "Observability", fields: [{ key: "stack", label: "Stack", options: ["Grafana + Prometheus", "Datadog", "Sentry", "New Relic", "OpenTelemetry", "Grafana Loki"], needed: true }, { key: "watches", label: "Watches", options: ["Metrics", "Logs", "Traces", "Errors", "Uptime"], many: true, needed: true }, { key: "alerts", label: "Alerts to", options: ["Slack", "Email", "PagerDuty", "Opsgenie"], many: true }] },
  analytics: { label: "Analytics", fields: [{ key: "provider", label: "Provider", options: ["PostHog", "Google Analytics", "Mixpanel", "Amplitude", "Plausible"], needed: true }, { key: "tracks", label: "Tracks", options: ["Events", "Page views", "Funnels", "Retention", "Feature flags"], many: true, needed: true }] },
  secrets: { label: "Secrets & config", fields: [{ key: "provider", label: "Provider", options: ["Vault", "AWS Secrets Manager", "Doppler", "SSM Parameter Store", ".env files"], needed: true }, { key: "rotation", label: "Rotation", options: ["Automatic", "Manual", "None"] }] },
  llm: { label: "AI model", fields: [{ key: "provider", label: "Provider", options: ["Anthropic", "OpenAI", "Google", "Mistral", "Local (Ollama)", "AWS Bedrock"], needed: true }, { key: "use", label: "Used for", options: ["Chat / assistant", "RAG", "Agents / tools", "Embeddings", "Vision", "Classification"], many: true, needed: true }, { key: "fallback", label: "When it is slow or down", options: ["Fall back to another model", "Queue and retry", "Tell the user"] }] },
  vectordb: { label: "Vector DB", fields: [{ key: "engine", label: "Engine", options: ["pgvector", "Pinecone", "Weaviate", "Qdrant", "Chroma", "Milvus"], needed: true }, { key: "distance", label: "Distance", options: ["Cosine", "Dot product", "Euclidean"] }] },
} satisfies Record<string, { label: string; fields: Field[] }>;
export type Kind = keyof typeof KINDS;
export const fieldsOf = (kind: Kind): Field[] => KINDS[kind].fields;

/** The palette, grouped so the long list of parts stays readable. Every kind appears once (a test checks it). */
export const GROUPS: { label: string; kinds: Kind[] }[] = [
  { label: "Compute", kinds: ["web", "frontend", "mobile", "api", "worker"] },
  { label: "Data & storage", kinds: ["database", "cache", "queue", "search", "vectordb", "storage"] },
  { label: "Network & edge", kinds: ["cdn", "balancer", "gateway", "realtime"] },
  { label: "Platform", kinds: ["auth", "scheduler", "email", "secrets", "observability", "analytics"] },
  { label: "AI & integrations", kinds: ["llm", "service"] },
];

/** Managed/third-party parts: they are hosted by someone else, so "where does it run?" is not asked of them. */
export const MANAGED = new Set<Kind>(["service", "cdn", "auth", "email", "llm", "analytics"]);

export const PLACE_FIELDS: Field[] = [
  { key: "containers", label: "Containers", options: ["None", "Docker", "Docker Compose", "Kubernetes"], needed: true },
  { key: "hosting", label: "Hosting", options: ["VPS", "AWS", "Google Cloud", "Azure", "Render", "Railway", "Fly.io", "Vercel", "On premises"], needed: true },
  { key: "environments", label: "Environments", options: ["Local", "Staging", "Production"], many: true, needed: true },
  { key: "delivery", label: "How it is deployed", options: ["On every push to main", "By hand", "On a version tag"] },
];

export type Spec = Record<string, string | string[]>;
interface Described {
  id: string;
  name: string;
  spec: Spec;
  /** Free text, in Markdown. */
  notes: string;
  /** Fields the agent filled in by itself. The user has not confirmed them. */
  suggested: string[];
}
export interface Card extends Described {
  kind: Kind;
  x: number;
  y: number;
  /** Where it runs. */
  place?: string;
}
export type Place = Described;
export interface Link {
  from: string;
  to: string;
  label: string;
}
export interface Architecture {
  name: string;
  summary: string;
  cards: Card[];
  links: Link[];
  places: Place[];
}

export const CARD = { w: 200, h: 80 };
const STEP = 20;
export const snap = (n: number) => Math.round(n / STEP) * STEP;
const MAX = { cards: 30, places: 10, side: 10_000 };
const ID = /^[a-z0-9][a-z0-9-]{0,39}$/;

export const EMPTY: Architecture = { name: "Untitled", summary: "", cards: [], links: [], places: [] };

/** Reads architecture.json. Every problem is for the agent to fix; without any, `doc` is complete. */
export function parse(text: string): { doc?: Architecture; problems: string[] } {
  let raw: Record<string, unknown>;
  try {
    raw = JSON.parse(text);
  } catch (error) {
    return { problems: [`it is not valid JSON: ${error instanceof Error ? error.message : error}`] };
  }
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return { problems: ["it must be a JSON object"] };
  const problems: string[] = [];
  const isText = (v: unknown, max: number) => typeof v === "string" && v.length <= max;
  if (!isText(raw.name, 60) || !(raw.name as string).trim()) problems.push("name: a text of up to 60 letters");
  if (raw.summary !== undefined && !isText(raw.summary, 300)) problems.push("summary: a text of up to 300 letters");
  const list = (key: string, max: number): Record<string, unknown>[] => {
    const v = raw[key] ?? [];
    if (Array.isArray(v) && v.length <= max && v.every((x) => x && typeof x === "object")) return v;
    problems.push(`${key}: a list of up to ${max} objects`);
    return [];
  };
  const ids = new Set<string>();
  const described = (v: Record<string, unknown>, where: string, fields: Field[]): Described => {
    if (typeof v.id !== "string" || !ID.test(v.id)) problems.push(`${where}.id: lowercase letters, digits and "-"`);
    else if (ids.has(v.id)) problems.push(`${where}.id: "${v.id}" is taken`);
    ids.add(String(v.id));
    if (!isText(v.name, 40) || !(v.name as string).trim()) problems.push(`${where}.name: a text of up to 40 letters`);
    if (v.notes !== undefined && !isText(v.notes, 20_000)) problems.push(`${where}.notes: a text`);
    const spec: Spec = {};
    const given = v.spec ?? {};
    if (typeof given !== "object" || Array.isArray(given)) problems.push(`${where}.spec: an object`);
    else
      for (const [key, value] of Object.entries(given as object)) {
        const f = fields.find((x) => x.key === key);
        if (!f) problems.push(`${where}.spec.${key}: there is no such field (${fields.map((x) => x.key).join(", ")}); write it in notes`);
        else if (f.many ? !(Array.isArray(value) && value.every((x) => f.options.includes(x))) : !isText(value, 200)) problems.push(`${where}.spec.${key}: ${f.many ? `a list with some of: ${f.options.join(", ")}` : "a text of up to 200 letters"}`);
        else spec[key] = value;
      }
    const suggested = v.suggested ?? [];
    if (!Array.isArray(suggested) || !suggested.every((k) => fields.some((f) => f.key === k))) problems.push(`${where}.suggested: names of fields of its spec`);
    return { id: String(v.id), name: String(v.name), spec, notes: typeof v.notes === "string" ? v.notes : "", suggested: Array.isArray(suggested) ? suggested.filter((k) => isFilled(spec[k])) : [] };
  };
  const cards = list("cards", MAX.cards).map((v, i): Card => {
    const where = `cards[${i}]`;
    const kind = Object.hasOwn(KINDS, String(v.kind)) ? (v.kind as Kind) : undefined;
    if (!kind) problems.push(`${where}.kind: one of ${Object.keys(KINDS).join(", ")}`);
    for (const k of ["x", "y"]) if (!Number.isFinite(v[k]) || Math.abs(v[k] as number) > MAX.side) problems.push(`${where}.${k}: a number`);
    return { ...described(v, where, kind ? fieldsOf(kind) : []), kind: kind ?? "web", x: Number(v.x), y: Number(v.y), ...(v.place ? { place: String(v.place) } : {}) };
  });
  const cardIds = new Set(ids);
  const places = list("places", MAX.places).map((v, i) => described(v, `places[${i}]`, PLACE_FIELDS));
  cards.forEach((c, i) => c.place && !places.some((p) => p.id === c.place) && problems.push(`cards[${i}].place: there is no place "${c.place}"`));
  const pairs = new Set<string>();
  const links = list("links", 100).map((v, i): Link => {
    const l = { from: String(v.from), to: String(v.to), label: typeof v.label === "string" ? v.label : "" };
    const pair = [l.from, l.to].sort().join("|");
    if (!cardIds.has(l.from) || !cardIds.has(l.to) || l.from === l.to) problems.push(`links[${i}]: from and to are ids of two different cards`);
    else if (pairs.has(pair)) problems.push(`links[${i}]: "${l.from}" and "${l.to}" are already linked; use one link`);
    pairs.add(pair);
    if (l.label.length > 60) problems.push(`links[${i}].label: up to 60 letters`);
    return l;
  });
  return problems.length ? { problems } : { doc: { name: String(raw.name), summary: String(raw.summary ?? ""), cards, links, places }, problems };
}

export const isFilled = (v: string | string[] | undefined) => (Array.isArray(v) ? v.length > 0 : !!v?.trim());

/** Whether two cards are one on top of the other. */
export const overlap = (a: Card, b: Card) => Math.abs(a.x - b.x) < CARD.w && Math.abs(a.y - b.y) < CARD.h;

// ---- changes, each giving a new document

const newId = (doc: Architecture, base: string) => {
  const taken = new Set([...doc.cards, ...doc.places].map((x) => x.id));
  for (let n = 1; ; n++) if (!taken.has(n === 1 ? base : `${base}-${n}`)) return n === 1 ? base : `${base}-${n}`;
};
/** A new card near a point, where there is room. */
export function addCard(doc: Architecture, kind: Kind, x: number, y: number): { doc: Architecture; id: string } {
  const id = newId(doc, kind);
  const n = id.slice(kind.length + 1);
  const card: Card = { id, kind, name: KINDS[kind].label + (n && ` ${n}`), x: snap(x), y: snap(y), spec: {}, notes: "", suggested: [] };
  while (doc.cards.some((c) => overlap(c, card))) card.y += CARD.h + STEP * 2;
  return { doc: { ...doc, cards: [...doc.cards, card] }, id };
}
export function addPlace(doc: Architecture): { doc: Architecture; id: string } {
  const id = newId(doc, "place");
  return { doc: { ...doc, places: [...doc.places, { id, name: "Server", spec: {}, notes: "", suggested: [] }] }, id };
}
export function addLink(doc: Architecture, from: string, to: string): Architecture {
  const there = doc.links.some((l) => (l.from === from && l.to === to) || (l.from === to && l.to === from));
  return from === to || there ? doc : { ...doc, links: [...doc.links, { from, to, label: "" }] };
}
export function remove(doc: Architecture, id: string): Architecture {
  return {
    ...doc,
    cards: doc.cards.filter((c) => c.id !== id).map((c) => (c.place === id ? { ...c, place: undefined } : c)),
    places: doc.places.filter((p) => p.id !== id),
    links: doc.links.filter((l) => l.from !== id && l.to !== id),
  };
}
export function change<T extends Card | Place>(doc: Architecture, id: string, to: Partial<T>): Architecture {
  const apply = <D extends Described>(list: D[]) => list.map((x) => (x.id === id ? { ...x, ...to } : x));
  return { ...doc, cards: apply(doc.cards), places: apply(doc.places) };
}
/** A field chosen by the user: from here on it is not the agent's suggestion. */
export function choose(doc: Architecture, of: Card | Place, key: string, value: string | string[]): Architecture {
  return change(doc, of.id, { spec: { ...of.spec, [key]: value }, suggested: of.suggested.filter((k) => k !== key) });
}

// ---- what is still open

export interface Question {
  /** The card or place it is about. */
  about: string;
  text: string;
}
export function questions(doc: Architecture): Question[] {
  const out: Question[] = [];
  const ask = (about: string, text: string) => out.push({ about, text });
  const empty = (x: Described, fields: Field[]) => {
    const open = fields.filter((f) => f.needed && !isFilled(x.spec[f.key])).map((f) => f.label);
    if (open.length) ask(x.id, `Not decided: ${open.join(", ")}`);
  };
  for (const c of doc.cards) {
    empty(c, fieldsOf(c.kind));
    const text = (key: string) => String(c.spec[key] ?? "");
    const linked = doc.links.filter((l) => l.from === c.id || l.to === c.id).map((l) => doc.cards.find((x) => x.id === (l.from === c.id ? l.to : l.from)));
    if (c.kind === "database") {
      const scaling = text("scaling");
      if (/horizontal/i.test(scaling) && !/replica|shard/i.test(scaling)) ask(c.id, "Horizontal in which way? Read replicas are simpler, but one server still takes every write. Sharding splits the writes too, and is much harder to run.");
      if (/sqlite/i.test(text("engine")) && /horizontal/i.test(scaling)) ask(c.id, "SQLite is one file on one computer: it does not scale horizontally by itself.");
      if (/shard/i.test(scaling) && !/shard|partition/i.test(c.notes)) ask(c.id, "Sharding: which column decides where each row lives? Write it in the notes.");
    }
    if (c.kind === "queue" && !linked.some((x) => x?.kind === "worker")) ask(c.id, "Who takes the messages? No worker is linked to it.");
    if (doc.cards.length > 1 && !linked.length) ask(c.id, "Nothing is linked to it.");
    if (!c.place && !MANAGED.has(c.kind)) ask(c.id, "Where does it run? It is outside every place.");
  }
  for (const p of doc.places) empty(p, PLACE_FIELDS);
  return out;
}

// ---- the text for the agents

/** The user's text, with its headings under the card's own. */
const under = (notes: string) => {
  const top = Math.min(...[...notes.matchAll(/^(#{1,6})\s/gm)].map((m) => m[1]!.length));
  return notes.trim().replace(/^#{1,6}(?=\s)/gm, (h) => "#".repeat(Math.min(6, h.length + Math.max(0, 3 - top))));
};
const line = (s: string) => s.replace(/\s+/g, " ").trim();
export function toMarkdown(doc: Architecture): string {
  const name = (id: string) => line(doc.cards.find((c) => c.id === id)?.name ?? id);
  const open = questions(doc);
  const details = (x: Described, fields: Field[]) =>
    fields.flatMap((f) => {
      const v = x.spec[f.key];
      if (!isFilled(v)) return f.needed ? [`- ${f.label}: **to decide**`] : [];
      return [`- ${f.label}: ${line(Array.isArray(v) ? v.join(", ") : v!)}${x.suggested.includes(f.key) ? " _(suggested by the AI, not confirmed)_" : ""}`];
    });
  const out = [
    `<!-- Made by phx from ${FILES.architecture}. Change it on the architecture page: what is written here is lost. -->`,
    `# ${line(doc.name)}`,
    ...(doc.summary.trim() ? ["", line(doc.summary)] : []),
  ];
  for (const c of doc.cards) {
    out.push("", `## ${line(c.name)}`, "", `- Kind: ${KINDS[c.kind].label}`, ...details(c, fieldsOf(c.kind)));
    const place = doc.places.find((p) => p.id === c.place);
    if (place) out.push(`- Runs in: ${line(place.name)}`);
    for (const l of doc.links) if (l.from === c.id) out.push(`- Calls ${name(l.to)}${l.label.trim() ? `: ${line(l.label)}` : ""}`);
    if (c.notes.trim()) out.push("", under(c.notes));
  }
  for (const p of doc.places) {
    out.push("", `## Deploy: ${line(p.name)}`, "", ...details(p, PLACE_FIELDS));
    if (p.notes.trim()) out.push("", under(p.notes));
  }
  if (open.length) {
    out.push("", "## To decide", "", "Ask the user before writing code that depends on one of these. Do not assume.", "");
    for (const q of open) out.push(`- ${line([...doc.cards, ...doc.places].find((x) => x.id === q.about)?.name ?? q.about)}: ${q.text}`);
  }
  return `${out.join("\n")}\n`;
}

// ---- drawing

export const ICON = /^[a-z0-9][a-z0-9.-]*(\/[A-Za-z0-9-]+)?$/;
const LOGOS: Record<string, string> = {
  "next.js": "nextjs", react: "react", remix: "remix", nuxt: "nuxt", sveltekit: "svelte", angular: "angular", laravel: "laravel", django: "django", express: "express", fastify: "fastify", nestjs: "nestjs", hono: "hono", fastapi: "fastapi", "spring boot": "spring",
  mysql: "mysql", postgresql: "postgresql", postgres: "postgresql", sqlite: "sqlite", mariadb: "mariadb", mongodb: "mongodb", redis: "redis", rabbitmq: "rabbitmq", kafka: "kafka", stripe: "stripe", whatsapp: "whatsapp", resend: "resend", twilio: "twilio", openai: "openai", anthropic: "anthropic",
  typescript: "typescript", javascript: "javascript", python: "python", go: "go", java: "java", php: "php", rust: "rust",
};
/** The logo of what a card is made with, when it is a known brand. */
export function logoOf(c: Card): string | undefined {
  for (const key of ["framework", "engine", "provider", "language"]) {
    const logo = LOGOS[String(c.spec[key] ?? "").trim().toLowerCase()];
    if (logo) return logo;
  }
  return undefined;
}
/** What a card says under its name: its main choices. */
export const brief = (c: Card) => ["framework", "engine", "provider", "language", "platform", "stack", "rendering", "trigger", "architecture"].map((k) => c.spec[k]).filter((v): v is string => typeof v === "string" && isFilled(v)).slice(0, 2).join(" · ");

export function placeBox(id: string, cards: Card[]) {
  const mine = cards.filter((c) => c.place === id);
  if (!mine.length) return undefined;
  const x = Math.min(...mine.map((c) => c.x)) - 24;
  const y = Math.min(...mine.map((c) => c.y)) - 48;
  return { x, y, w: Math.max(...mine.map((c) => c.x)) + CARD.w + 24 - x, h: Math.max(...mine.map((c) => c.y)) + CARD.h + 24 - y };
}

/** The place whose box a card is drawn in without running there: it looks like it does. */
export function wrongBox(c: Card, doc: Pick<Architecture, "cards" | "places">): Place | undefined {
  return doc.places.find((p) => {
    const b = p.id !== c.place && placeBox(p.id, doc.cards);
    return b && c.x < b.x + b.w && c.x + CARD.w > b.x && c.y < b.y + b.h && c.y + CARD.h > b.y;
  });
}

/** The curve between two cards, leaving by the sides that face each other, and the middle of it. */
export function curve(a: Pick<Card, "x" | "y">, b: Pick<Card, "x" | "y">) {
  const [dx, dy] = [b.x - a.x, b.y - a.y];
  const flat = Math.abs(dx) / CARD.w >= Math.abs(dy) / CARD.h;
  const s = Math.sign(flat ? dx : dy) || 1;
  const edge = (c: Pick<Card, "x" | "y">, side: number) => (flat ? [c.x + CARD.w / 2 + (side * CARD.w) / 2, c.y + CARD.h / 2] : [c.x + CARD.w / 2, c.y + CARD.h / 2 + (side * CARD.h) / 2]) as [number, number];
  const [p, q] = [edge(a, s), edge(b, -s)];
  const bend = Math.max(30, Math.abs(flat ? q[0] - p[0] : q[1] - p[1]) / 2) * s;
  const [m, n] = flat ? [[p[0] + bend, p[1]], [q[0] - bend, q[1]]] : [[p[0], p[1] + bend], [q[0], q[1] - bend]];
  return { d: `M${p.join(" ")}C${m!.join(" ")} ${n!.join(" ")} ${q.join(" ")}`, x: (p[0] + q[0]) / 2, y: (p[1] + q[1]) / 2 };
}
