/** The map of the security tab: how the results of the audit and of the attack become paths to the data, and which cuts close
 *  them. No drawing here. What a flaw leads to comes from its kind (probe or CWE): it is what that kind of flaw gives to an
 *  attacker, not a step phx took. */
import type { AttackFinding, Exchange } from "./attack";
import { type Finding, type Report, SEVERITY_ORDER, type Severity, type Topic } from "./audit";
import type { Block } from "./engine";

/** The line of the code that declares a route (crates/security/src/routes.rs). */
export interface Place {
  path: string;
  file: string;
  line: number;
  context: { from: number; lines: string[] };
}

export type Who = "anyone" | "customer" | "repo";
export const WHO: Record<Who, { title: string; sub: string }> = {
  anyone: { title: "Anyone", sub: "no account" },
  customer: { title: "Customer", sub: "logged in" },
  repo: { title: "Repo reader", sub: "can clone the code" },
};
export const WHOS = Object.keys(WHO) as Who[];

export type ReachId = "login" | "session" | "internal" | "files" | "server" | "key";
interface Reach {
  title: string;
  sub: string;
  /** It goes on to the data. */
  data: boolean;
  /** One change here closes every path that goes through it; without it, each flaw has to be fixed. */
  todo?: string;
}
export const REACH: Record<ReachId, Reach> = {
  login: { title: "Stolen login", sub: "one person at a time", data: false },
  session: { title: "Someone's session", sub: "acts as that person", data: true, todo: "Keep the session cookie away from scripts and other sites (HttpOnly, SameSite) and add a Content-Security-Policy." },
  internal: { title: "Internal network", sub: "what only the server opens", data: true, todo: "Ask for a password in the internal services: being inside the network must not be enough." },
  files: { title: "Files of the server", sub: "code, settings and keys", data: true, todo: "Keep keys and settings out of the folders that the app can read or serve." },
  server: { title: "Code on the server", sub: "full control of the app", data: true },
  key: { title: "A working key", sub: "opens what the key opens", data: true },
};

export interface Flaw {
  id: string;
  who: Who;
  title: string;
  /** "GET /go?to=" or "src/db.ts:41". */
  where: string;
  severity: Severity;
  cwe?: string;
  what: string;
  todo: string;
  /** Undefined: phx does not know a way from it to anything. */
  to?: ReachId | "data";
  /** What the running copy answered. */
  proof?: Exchange;
  /** How to read that answer. */
  reading?: string;
  /** Where the code declares the route that was attacked. */
  place?: Place;
  /** What the scanners pointed at in the code. */
  code: Finding[];
}

interface Kind {
  title: string;
  to?: Flaw["to"];
  todo: string;
}
const SQL: Kind = { title: "SQL injection", to: "data", todo: "Send the values as parameters of the query (? or :name), never inside its text." };
const PROBES: Record<string, Kind> = {
  "sqli-error": SQL,
  "sqli-blind": SQL,
  "reflected-xss": { title: "Script in a link", to: "session", todo: "Escape the value before writing it into the page, or let the template do it." },
  "stored-xss": { title: "Script kept in the page", to: "session", todo: "Escape the stored value when it is shown; if it must be HTML, clean it first." },
  csrf: { title: "Form sent by another site", to: "session", todo: "Ask for a CSRF token in the form and set SameSite in the session cookie." },
  "open-redirect": { title: "Open redirect", to: "login", todo: "Accept only paths of this site, or addresses of a fixed list." },
  "command-injection": { title: "Runs a system command", to: "server", todo: "Call the program with a list of arguments, without a shell." },
  ssti: { title: "Template runs the input", to: "server", todo: "Give the value to the template as data, never as part of the template." },
  "file-upload": { title: "Upload of any file", to: "server", todo: "Check the type and the size, give the file a new name, and keep it out of the served folders." },
  ssrf: { title: "Server fetches any URL", to: "internal", todo: "Accept only addresses of a fixed list, and check again after a redirect." },
  xxe: { title: "XML reads other files", to: "files", todo: "Turn external entities off in the XML parser." },
  "exposed-files": { title: "Internal files served", to: "files", todo: "Serve only the public folder, and block names that start with a dot." },
  "path-confinement": { title: "Folder out of the project", to: "files", todo: "Resolve the full path and refuse it when it is out of the allowed folder." },
  "guard-bypass": { title: "API open to other sites", to: "server", todo: "Check Origin and Host in every route before doing anything." },
  "broken-access": { title: "Reads another's record", to: "data", todo: "Check that the record belongs to who asks, in the query itself." },
  "security-headers": { title: "Missing headers", todo: "Send Content-Security-Policy, X-Content-Type-Options and frame-ancestors in every page." },
  "open-ports": { title: "Open ports", todo: "Close what is not used, or let it answer only to this computer." },
};

const CWES: [Flaw["to"], number[]][] = [
  ["data", [89, 943, 284, 285, 639, 862, 863]],
  ["session", [79, 80, 352]],
  ["login", [601]],
  ["internal", [918]],
  ["files", [22, 23, 73, 611]],
  ["server", [77, 78, 94, 95, 96, 434, 502, 1336]],
  ["key", [259, 321, 798]],
];
/** The CWE numbers in "CWE-89" or "CWE-89: Improper…". */
const cwesOf = (refs: string[]) => refs.flatMap((r) => /^CWE-(\d+)/i.exec(r)?.[1] ?? []).map(Number);
const leadOf = (cwes: number[]) => CWES.find(([, list]) => cwes.some((c) => list.includes(c)))?.[0];

/** The address without the attack that was in it: "/search?q=<svg…>" is "/search?q=". */
export function routeOf(path: string): string {
  const [route = "", query] = path.split("?");
  return query ? `${route}?${query.split("&").map((p) => `${p.split("=")[0]}=`).join("&")}` : route;
}

/** In an access test the last answer is the one that leaked; in the others the first one is the proof. */
const proofOf = (f: AttackFinding) => (f.probe === "broken-access" ? f.proof.at(-1) : f.proof[0]);

function fromAttack(f: AttackFinding, places: Place[]): Flaw {
  const kind = PROBES[f.probe] ?? { title: f.title, to: leadOf(cwesOf(f.cwe)), todo: f.reading };
  const proof = proofOf(f);
  return {
    id: `api:${f.probe}`,
    who: f.probe === "broken-access" && !/^a signed-out/i.test(f.title) ? "customer" : "anyone",
    title: kind.title,
    where: proof ? `${proof.method} ${routeOf(proof.path)}` : f.title,
    severity: f.severity,
    cwe: f.cwe[0],
    what: f.what,
    todo: kind.todo,
    to: kind.to,
    proof,
    reading: f.reading,
    place: places.find((p) => p.path === proof?.path),
    code: [],
  };
}

function fromCode(t: Topic): Flaw {
  const first = t.findings[0];
  const cwes = cwesOf(t.findings.flatMap((f) => f.refs));
  const to = first?.scanner === "secrets" ? "key" : leadOf(cwes);
  const more = t.findings.length > 1 ? ` +${t.findings.length - 1}` : "";
  return {
    id: `code:${t.id}`,
    who: to === "key" ? "repo" : "anyone",
    title: t.title,
    where: `${first?.where ?? ""}${more}`,
    severity: t.severity,
    cwe: cwes[0] ? `CWE-${cwes[0]}` : undefined,
    what: t.what,
    todo: t.fix,
    // A package may have the flaw without the app using that part; "last" is a test or a likely false alarm.
    to: t.priority === "last" || first?.scanner === "deps" ? undefined : to,
    code: t.findings,
  };
}

/** Every flaw once. What the attack got through and a scanner points at in the same file, with the same CWE, is one flaw seen twice. */
export function flawsOf(attacks: AttackFinding[], report: Report | undefined, places: Place[]): Flaw[] {
  const live: Flaw[] = [];
  for (const f of attacks.filter((a) => a.verdict === "vulnerable").map((a) => fromAttack(a, places))) {
    // Two probes can prove the same hole.
    if (!live.some((l) => l.title === f.title && l.where === f.where)) live.push({ ...f, id: `${f.id}:${f.where}` });
  }
  const topics = (report?.topics ?? []).flatMap((t) => {
    const left = t.findings.filter((found) => {
      const twin = live.find((l) => l.place && l.place.file === found.file?.replaceAll("\\", "/") && l.to === leadOf(cwesOf(found.refs)) && l.to);
      twin?.code.push(found);
      return !twin;
    });
    return left.length ? [fromCode({ ...t, findings: left })] : [];
  });
  return [...live, ...topics];
}

export const seenLive = (f: Flaw) => !!f.proof || f.id.startsWith("api:");
export const reachKey = (id: ReachId) => `reach:${id}`;
const via = (f: Flaw) => (f.to && f.to !== "data" ? f.to : undefined);
/** Whether there is a way from it to the data. */
export const leads = (f: Flaw) => f.to === "data" || (!!f.to && REACH[f.to as ReachId].data);
export const isOpen = (f: Flaw, cuts: ReadonlySet<string>) => {
  const reach = via(f);
  return leads(f) && !cuts.has(f.id) && !(reach && cuts.has(reachKey(reach)));
};

/** The fewest cuts that leave no way to the data. A flaw has one way on, so each one is closed by itself or where they meet. */
export function shortestPlan(flaws: Flaw[]): string[] {
  const behind = new Map<string, Flaw[]>();
  for (const f of flaws.filter(leads)) {
    const reach = via(f);
    const at = reach && REACH[reach].todo ? reachKey(reach) : f.id;
    behind.set(at, [...(behind.get(at) ?? []), f]);
  }
  return [...behind].map(([at, list]) => (list.length > 1 ? at : list[0]!.id));
}

/** The cut that closes most of the paths still open; when equal, the one with the worst flaw. */
export function bestCut(flaws: Flaw[], cuts: ReadonlySet<string>): { id: string; closes: number } | undefined {
  const open = flaws.filter((f) => isOpen(f, cuts));
  const all = shortestPlan(open).map((id) => {
    const closed = open.filter((f) => !isOpen(f, new Set([id])));
    return { id, closes: closed.length, worst: Math.min(...closed.map((f) => SEVERITY_ORDER.indexOf(f.severity))) };
  });
  const best = all.sort((a, b) => b.closes - a.closes || a.worst - b.worst)[0];
  return best && { id: best.id, closes: best.closes };
}

export const CARD = { h: 56, who: { x: 0, w: 184 }, flaw: { x: 244, w: 256 }, reach: { x: 560, w: 216 }, data: { x: 836, w: 176 } };
const PITCH = 84;
export const TOP = 44;
/** Where each card goes: each one beside what it is linked to, and none over another. */
export function layout(flaws: Flaw[]) {
  const ordered = WHOS.flatMap((w) => flaws.filter((f) => f.who === w));
  const flawY = new Map(ordered.map((f, i) => [f.id, TOP + i * PITCH]));
  const middle = (list: Flaw[]) => list.reduce((sum, f) => sum + flawY.get(f.id)!, 0) / list.length;
  const height = TOP + Math.max(ordered.length, 3) * PITCH;
  const spread = <T extends string>(wanted: [T, number][]) => {
    const sorted = [...wanted].sort((a, b) => a[1] - b[1]);
    let free = TOP;
    return new Map(sorted.map(([id, y]) => {
      const at = Math.max(y, free);
      free = at + PITCH;
      return [id, at];
    }));
  };
  const who = spread(WHOS.map((w, i): [Who, number] => {
    const own = ordered.filter((f) => f.who === w);
    const before = ordered.filter((f) => WHOS.indexOf(f.who) < i).length;
    return [w, own.length ? middle(own) : TOP + before * PITCH];
  }));
  const used = [...new Set(ordered.flatMap((f) => via(f) ?? []))];
  const reach = spread(used.map((r): [ReachId, number] => [r, middle(ordered.filter((f) => f.to === r))]));
  const leading = ordered.filter(leads);
  const data = leading.length ? middle(leading) : TOP + PITCH;
  const bottom = Math.max(height, data + PITCH, ...[...who.values(), ...reach.values()].map((y) => y + PITCH));
  return { ordered, flawY, who, reach, data, width: CARD.data.x + CARD.data.w, height: bottom };
}

/** The last address of this computer that the conversation mentions: the app that is being built. */
export function addressIn(blocks: Block[]): string | undefined {
  const local = /https?:\/\/(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])(?::\d+)?/gi;
  for (const b of [...blocks].reverse()) {
    const text = b.kind === "shell" ? b.output : b.kind === "tool" ? (b.result ?? "") : b.kind === "user" || b.kind === "text" ? b.text : "";
    const last = text.match(local)?.at(-1);
    if (last) return last.replace("0.0.0.0", "127.0.0.1");
  }
  return undefined;
}

/** The files the conversation changed, the last one first. */
export function filesIn(blocks: Block[]): string[] {
  const changed = blocks.flatMap((b) => (b.kind === "tool" && b.diff && typeof b.input.file_path === "string" ? [b.input.file_path] : []));
  return [...new Set(changed.reverse())];
}

/** The part of an answer that proves the flaw: where it was sent to, or the text around what was injected. */
export function telling(e: Exchange): string {
  const to = Object.entries(e.resHeaders).find(([k]) => k.toLowerCase() === "location")?.[1];
  if (e.status >= 300 && e.status < 400 && to) return `→ ${to}`;
  const body = e.resBody.replace(/\s+/g, " ").trim();
  const sent = [...new URLSearchParams(e.path.split("?")[1] ?? "").values()].find((v) => v.length > 3 && body.includes(v));
  const from = sent ? Math.max(0, body.indexOf(sent) - 20) : 0;
  const part = body.slice(from, from + 160);
  return `${from ? "…" : ""}${part}${from + 160 < body.length ? "…" : ""}`;
}
