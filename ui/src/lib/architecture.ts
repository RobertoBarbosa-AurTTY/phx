/**
 * The architecture of a project, in its docs/: architecture.json is what the page draws and edits; the text made from it,
 * architecture.generated.md, is what the agents read. screens.json holds the screens, opened in the studio.
 */
export const FILES = { architecture: "architecture.json", screens: "screens.json", prd: "PRD.md", spec: "SPEC.md", rules: "CLAUDE.md" } as const;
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
/** What the user writes, for the whole project (a file) and for each part (in the drawing). Agents follow both. */
export const DOCS = [
  { name: "prd", part: "prd", label: "PRD", path: "docs/PRD.md", about: "what it is for, and for whom", template: "## What it is\n\n\n## For whom\n\n\n## It must\n\n- \n\n## Left out for now\n\n- \n" },
  { name: "spec", part: "notes", label: "SPEC", path: "docs/SPEC.md", about: "what it does, and how to tell that it is done", template: "## S1 · \n\n\n**Done when:**\n\n- [ ] \n" },
  { name: "rules", part: "rules", label: "CLAUDE.md", path: "CLAUDE.md", about: "the rules the AI follows when it writes the code", template: "## Always\n\n- \n\n## Never\n\n- \n\n## Before saying it is done\n\n- \n" },
] as const satisfies { name: FileName; part: "prd" | "notes" | "rules"; label: string; path: string; about: string; template: string }[];
export type Doc = (typeof DOCS)[number];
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
  web: { label: "Web app", fields: [LANGUAGE, { key: "framework", label: "Framework", options: ["Next.js", "React", "Remix", "Nuxt", "SvelteKit", "Angular", "Laravel", "Django", "Rails"], needed: true }, PATTERN, ROUTING, AUTH, TESTS] },
  api: { label: "API", fields: [LANGUAGE, { key: "framework", label: "Framework", options: ["Express", "Fastify", "NestJS", "Hono", "FastAPI", "Django", "Spring Boot", "Gin", "Axum", "Laravel", "ASP.NET Core"], needed: true }, PATTERN, ROUTING, { key: "style", label: "Style", options: ["REST", "GraphQL", "tRPC", "gRPC"], needed: true }, AUTH, TESTS] },
  worker: { label: "Worker", fields: [LANGUAGE, { key: "trigger", label: "Runs when", options: ["A message arrives in the queue", "On a schedule", "An event happens"], needed: true }, { key: "retries", label: "When it fails", options: ["Try again with a growing wait", "Try again 3 times, then set it aside", "Do not try again"], needed: true }, TESTS] },
  database: { label: "Database", fields: [{ key: "engine", label: "Engine", options: ["MySQL", "PostgreSQL", "SQLite", "MariaDB", "MongoDB", "Supabase"], needed: true }, { key: "scaling", label: "Scaling", options: ["Vertical: a bigger server", "Horizontal: read replicas", "Horizontal: sharding"], needed: true }, { key: "access", label: "Access from the code", options: ["Prisma", "Drizzle", "TypeORM", "SQL by hand"], needed: true }, { key: "migrations", label: "Migrations", options: ["Made by the ORM", "SQL files"] }, { key: "backups", label: "Backups", options: ["Every day", "Continuous, to any point in time"], needed: true }] },
  queue: { label: "Queue", fields: [{ key: "engine", label: "Engine", options: ["Redis", "RabbitMQ", "Amazon SQS", "Kafka"], needed: true }, { key: "failed", label: "Messages that keep failing", options: ["Go to a dead-letter queue", "Are dropped"], needed: true }] },
  cache: { label: "Cache", fields: [{ key: "engine", label: "Engine", options: ["Redis", "Memcached", "In memory"], needed: true }, { key: "expiry", label: "Expires", options: ["After a time", "When the data changes"], needed: true }] },
  storage: { label: "File storage", fields: [{ key: "provider", label: "Provider", options: ["Amazon S3", "Cloudflare R2", "MinIO", "Local disk"], needed: true }, { key: "access", label: "Who can open the files", options: ["Anyone with the link", "Signed links that expire", "Only the server"], needed: true }] },
  service: { label: "Outside service", fields: [{ key: "provider", label: "Provider", options: ["Stripe", "Mercado Pago", "WhatsApp", "Telegram", "Twilio", "Google Maps", "Google Calendar", "GitHub", "Slack"], needed: true }, { key: "down", label: "When it is down", options: ["Keep it and try again later", "Tell the user", "Go on without it"], needed: true }] },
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
  llm: { label: "AI model", fields: [{ key: "provider", label: "Provider", options: ["Anthropic", "OpenAI", "Google", "Mistral", "Ollama", "AWS Bedrock"], needed: true }, { key: "use", label: "Used for", options: ["Chat / assistant", "RAG", "Agents / tools", "Embeddings", "Vision", "Classification"], many: true, needed: true }, { key: "fallback", label: "When it is slow or down", options: ["Fall back to another model", "Queue and retry", "Tell the user"] }] },
  vectordb: { label: "Vector DB", fields: [{ key: "engine", label: "Engine", options: ["pgvector", "Pinecone", "Weaviate", "Qdrant", "Chroma", "Milvus"], needed: true }, { key: "distance", label: "Distance", options: ["Cosine", "Dot product", "Euclidean"] }] },
} satisfies Record<string, { label: string; fields: Field[] }>;
export type Kind = keyof typeof KINDS;
export const fieldsOf = (kind: Kind): Field[] => KINDS[kind].fields;

/** The palette, grouped so the long list of parts stays readable. Every kind appears once (a test checks it). */
export type Tone = "blue" | "green" | "yellow" | "purple" | "teal";
export const GROUPS: { label: string; tone: Tone; kinds: Kind[] }[] = [
  { label: "Compute", tone: "blue", kinds: ["web", "frontend", "mobile", "api", "worker"] },
  { label: "Data & storage", tone: "green", kinds: ["database", "cache", "queue", "search", "vectordb", "storage"] },
  { label: "Network & edge", tone: "yellow", kinds: ["cdn", "balancer", "gateway", "realtime"] },
  { label: "Platform", tone: "purple", kinds: ["auth", "scheduler", "email", "secrets", "observability", "analytics"] },
  { label: "AI & integrations", tone: "teal", kinds: ["llm", "service"] },
];

export const toneOf = (kind: Kind): Tone => GROUPS.find((g) => g.kinds.includes(kind))!.tone;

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
  /** Its SPEC, in Markdown. */
  notes: string;
  /** Its PRD and its rules for the agents, in Markdown. */
  prd?: string;
  rules?: string;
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
    const texts = DOCS.map((d) => d.part);
    for (const k of texts) if (v[k] !== undefined && !isText(v[k], 20_000)) problems.push(`${where}.${k}: a text of up to 20000 letters`);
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
    return { id: String(v.id), name: String(v.name), spec, notes: typeof v.notes === "string" ? v.notes : "", ...(v.prd ? { prd: String(v.prd) } : {}), ...(v.rules ? { rules: String(v.rules) } : {}), suggested: Array.isArray(suggested) ? suggested.filter((k) => isFilled(spec[k])) : [] };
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
/** The language that a framework leaves no choice about. */
const SPEAKS: Record<string, string> = { "Next.js": "TypeScript", NestJS: "TypeScript", Angular: "TypeScript", FastAPI: "Python", Django: "Python", Laravel: "PHP", "Spring Boot": "Java", Gin: "Go", Axum: "Rust", "ASP.NET Core": "C#", Rails: "Ruby" };
/** The field that says what a part is made with. */
export const madeWith = (kind: Kind): Field | undefined => {
  const fields = fieldsOf(kind);
  return ["framework", "engine", "provider", "stack", "language"].map((key) => fields.find((f) => f.key === key)).find(Boolean);
};
/** A new card near a point, where there is room; `made`: what it is made with. */
export function addCard(doc: Architecture, kind: Kind, x: number, y: number, made?: string): { doc: Architecture; id: string } {
  const id = newId(doc, kind);
  const n = id.slice(kind.length + 1);
  const spec: Spec = {};
  const field = madeWith(kind);
  if (made && field) spec[field.key] = made;
  if (made && SPEAKS[made] && fieldsOf(kind).some((f) => f.key === "language")) spec.language = SPEAKS[made];
  const card: Card = { id, kind, name: (kind === "service" && made ? made.slice(0, 36) : KINDS[kind].label) + (n && ` ${n}`), x: snap(x), y: snap(y), spec, notes: "", suggested: [] };
  const near = (c: Card) => Math.abs(c.x - card.x) < CARD.w + STEP && Math.abs(c.y - card.y) < CARD.h + STEP;
  while (doc.cards.some(near)) card.y += CARD.h + STEP * 2;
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
/** Takes one end of a link to another card. */
export function moveLink(doc: Architecture, link: Link, end: "from" | "to", id: string): Architecture {
  const to = { ...link, [end]: id };
  const same = (l: Link) => l.from === link.from && l.to === link.to;
  const taken = doc.links.some((l) => !same(l) && [l.from, l.to].sort().join() === [to.from, to.to].sort().join());
  return to.from === to.to || taken || link[end] === id ? doc : { ...doc, links: doc.links.map((l) => (same(l) ? to : l)) };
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
  /** How many things it asks for. */
  count: number;
}
export function questions(doc: Architecture): Question[] {
  const out: Question[] = [];
  const ask = (about: string, text: string, count = 1) => out.push({ about, text, count });
  const empty = (x: Described, fields: Field[]) => {
    const open = fields.filter((f) => f.needed && !isFilled(x.spec[f.key])).map((f) => f.label);
    if (open.length) ask(x.id, `Not decided: ${open.join(", ")}`, open.length);
  };
  for (const c of doc.cards) {
    empty(c, fieldsOf(c.kind));
    const text = (key: string) => String(c.spec[key] ?? "");
    const linked = doc.links.filter((l) => l.from === c.id || l.to === c.id).map((l) => doc.cards.find((x) => x.id === (l.from === c.id ? l.to : l.from)));
    if (c.kind === "database") {
      const scaling = text("scaling");
      if (/horizontal/i.test(scaling) && !/replica|shard/i.test(scaling)) ask(c.id, "Horizontal in which way? Read replicas are simpler, but one server still takes every write. Sharding splits the writes too, and is much harder to run.");
      if (/sqlite/i.test(text("engine")) && /horizontal/i.test(scaling)) ask(c.id, "SQLite is one file on one computer: it does not scale horizontally by itself.");
      if (/shard/i.test(scaling) && !/shard|partition/i.test(c.notes)) ask(c.id, "Sharding: which column decides where each row lives? Write it in its SPEC.");
    }
    if (c.kind === "queue" && !linked.some((x) => x?.kind === "worker")) ask(c.id, "Who takes the messages? No worker is linked to it.");
    if (doc.cards.length > 1 && !linked.length) ask(c.id, "Nothing is linked to it.");
    if (!c.place && !MANAGED.has(c.kind)) ask(c.id, "Where does it run? It is outside every place.");
  }
  for (const p of doc.places) empty(p, PLACE_FIELDS);
  return out;
}

/** How much is decided, and how many things are left in each card and place. */
export function progress(doc: Architecture) {
  const left = new Map<string, number>();
  for (const q of questions(doc)) left.set(q.about, (left.get(q.about) ?? 0) + q.count);
  const filled = (x: Described, fields: Field[]) => fields.filter((f) => f.needed && isFilled(x.spec[f.key])).length;
  const done = [...doc.cards.map((c) => filled(c, fieldsOf(c.kind))), ...doc.places.map((p) => filled(p, PLACE_FIELDS))].reduce((a, b) => a + b, 0);
  return { left, done, total: done + [...left.values()].reduce((a, b) => a + b, 0) };
}

// ---- the text for the agents

/** What the user wrote about a part, with its headings under the part's own. */
const written = (x: Described) => DOCS.flatMap((d) => (x[d.part]?.trim() ? ["", `### ${d.name === "rules" ? "Rules" : d.label}`, "", under(x[d.part]!)] : []));
const under = (notes: string) => {
  const top = Math.min(...[...notes.matchAll(/^(#{1,6})\s/gm)].map((m) => m[1]!.length));
  return notes.trim().replace(/^#{1,6}(?=\s)/gm, (h) => "#".repeat(Math.min(6, h.length + Math.max(0, 4 - top))));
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
    out.push(...written(c));
  }
  for (const p of doc.places) {
    out.push("", `## Deploy: ${line(p.name)}`, "", ...details(p, PLACE_FIELDS));
    out.push(...written(p));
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
  vue: "vue", svelte: "svelte", solid: "solidjs", astro: "astro", rails: "rails", "asp.net core": "dotnet", axum: "rust", gin: "go", "react native": "react", expo: "expo", flutter: "flutter", "swift (native)": "swift", "kotlin (native)": "kotlin",
  supabase: "supabase", memcached: "memcached", "amazon sqs": "aws", "amazon s3": "aws", "cloudflare r2": "cloudflare", nginx: "nginx", kong: "kong", "aws api gateway": "aws", cloudflare: "cloudflare", haproxy: "haproxy", "aws elb/alb": "aws", cloudfront: "aws", fastly: "fastly", akamai: "akamai",
  auth0: "auth0", clerk: "clerk", "firebase auth": "firebase", "aws cognito": "aws", keycloak: "keycloak", "supabase auth": "supabase", "socket.io": "socketio", pusher: "pusher", "supabase realtime": "supabase", elasticsearch: "elasticsearch", opensearch: "opensearch", algolia: "algolia", meilisearch: "meilisearch", typesense: "typesense", "postgres full-text": "postgresql",
  temporal: "temporal", airflow: "airflow", sendgrid: "sendgrid", "aws ses": "aws", mailgun: "mailgun", "grafana + prometheus": "grafana", datadog: "datadog", sentry: "sentry", opentelemetry: "opentelemetry", "grafana loki": "grafana", posthog: "posthog", amplitude: "amplitude", vault: "vault", "aws secrets manager": "aws", "ssm parameter store": "aws",
  google: "google", ollama: "ollama", "aws bedrock": "aws", pgvector: "postgresql", pinecone: "pinecone", weaviate: "weaviate", qdrant: "qdrant", milvus: "milvus", telegram: "telegram", "google maps": "google", "google calendar": "google", github: "github", slack: "slack", "c#": "c-sharp",
  typescript: "typescript", javascript: "javascript", python: "python", go: "go", java: "java", php: "php", rust: "rust",
};
export const brandOf = (name: string): string | undefined => LOGOS[name.trim().toLowerCase()];
/** The logo of what a card is made with, when it is a known brand. */
export function logoOf(c: Card): string | undefined {
  for (const key of ["framework", "engine", "provider", "stack", "language"]) {
    const logo = brandOf(String(c.spec[key] ?? ""));
    if (logo) return logo;
  }
  return undefined;
}
/** What a card says under its name: its main choices. */
export const brief = (c: Card) => ["framework", "engine", "provider", "language", "platform", "stack", "rendering", "trigger", "architecture"].map((k) => c.spec[k]).filter((v): v is string => typeof v === "string" && isFilled(v));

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

/** Between a card and the line, so that the arrow does not touch it. */
const GAP = 6;
type Point = { x: number; y: number };
/** Where a line leaves a card, and the way it goes from there. */
interface End extends Point {
  nx: number;
  ny: number;
}
type Side = "left" | "right" | "top" | "bottom";
const WAY: Record<Side, [number, number]> = { left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1] };

/** The side of a card that looks at a point `dx`, `dy` away from its middle. */
function facing(dx: number, dy: number): Side {
  // From side to side when there is room between the columns: up or down, it would cross the name of the place.
  if (Math.abs(dx) >= CARD.w + 40 || Math.abs(dx) / CARD.w >= Math.abs(dy) / CARD.h) return dx < 0 ? "left" : "right";
  return dy < 0 ? "top" : "bottom";
}
function endOf(card: Point, side: Side, shift = 0): End {
  const [nx, ny] = WAY[side];
  return { x: card.x + CARD.w / 2 + nx * (CARD.w / 2 + GAP) + (ny ? shift : 0), y: card.y + CARD.h / 2 + ny * (CARD.h / 2 + GAP) + (nx ? shift : 0), nx, ny };
}
/** One soft bend, that leaves and arrives straight into the cards; and its middle. */
function curve(a: End, b: End) {
  const reach = Math.max(24, Math.min(160, Math.hypot(b.x - a.x, b.y - a.y) * 0.45));
  const [c, e] = [a, b].map((p) => ({ x: p.x + p.nx * reach, y: p.y + p.ny * reach })) as [Point, Point];
  const mid = (k: "x" | "y") => (a[k] + 3 * c[k] + 3 * e[k] + b[k]) / 8;
  const at = (p: Point) => `${Math.round(p.x * 10) / 10} ${Math.round(p.y * 10) / 10}`;
  return { d: `M${at(a)}C${at(c)} ${at(e)} ${at(b)}`, x: mid("x"), y: mid("y") };
}

export interface Line extends Link {
  d: string;
  /** Where its label goes. */
  x: number;
  y: number;
  ends: { from: Point; to: Point };
}
/** Every link as a curve. The ones on the same side of a card leave it side by side, in the order of where they go, so that they do not cross. */
export function drawLines(cards: Card[], links: Link[]): Line[] {
  const byId = new Map(cards.map((c) => [c.id, c]));
  const known = links.flatMap((l) => {
    const [a, b] = [byId.get(l.from), byId.get(l.to)];
    return a && b ? [{ l, a, b, from: facing(b.x - a.x, b.y - a.y), to: facing(a.x - b.x, a.y - b.y) }] : [];
  });
  const crowd = new Map<string, { of: Link; far: number }[]>();
  const join = (card: Card, side: Side, of: Link, other: Card) => {
    const key = `${card.id} ${side}`;
    crowd.set(key, [...(crowd.get(key) ?? []), { of, far: WAY[side][0] ? other.y : other.x }].sort((p, q) => p.far - q.far));
  };
  for (const { l, a, b, from, to } of known) {
    join(a, from, l, b);
    join(b, to, l, a);
  }
  const shift = (card: Card, side: Side, of: Link) => {
    const all = crowd.get(`${card.id} ${side}`)!;
    return (all.findIndex((x) => x.of === of) - (all.length - 1) / 2) * Math.min(24, 60 / all.length);
  };
  return known.map(({ l, a, b, from, to }) => {
    const by = shift(a, from, l);
    const [p, q] = [endOf(a, from, by), endOf(b, to, shift(b, to, l))];
    const line = curve(p, q);
    // On a short line, straight or almost, the label would hide the arrow: it goes above; or below, away from the line over it.
    const off = p.nx && Math.abs(q.y - p.y) < 40 && Math.abs(q.x - p.x) < l.label.length * 6.6 + 76;
    return { ...l, ...line, y: !off ? line.y : by > 0 ? Math.max(p.y, q.y) + 17 : Math.min(p.y, q.y) - 17, ends: { from: p, to: q } };
  });
}
/** The line being drawn, from a card to the pointer. `back`: it is the start of the arrow that moves. */
export function looseLine(card: Card, to: Point, back = false): string {
  const [dx, dy] = [to.x - card.x - CARD.w / 2, to.y - card.y - CARD.h / 2];
  const side = facing(dx, dy);
  const [nx, ny] = WAY[side];
  const [a, b] = [endOf(card, side), { ...to, nx: -nx, ny: -ny }];
  return (back ? curve(b, a) : curve(a, b)).d;
}
