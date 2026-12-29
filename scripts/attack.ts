/**
 * Layer 2 of the security workbench, as a command you run exactly as the agent and the tab do:
 *   bun run attack <url>                 a readable report of the attacks and their proof
 *   bun run attack <url> --json          one JSON object at the end
 *   bun run attack <url> --ndjson        one JSON event per line, live (what the tab reads)
 *
 * It points the attacker at a RUNNING target and tries to break in, then prints the exact request and
 * response behind each result. It calls no model. The scope is locked by the network: a loopback URL
 * is your own copy and every attack may run; any other host runs only with --authorized (you confirm
 * written authorization), and a write/rce attack also needs --destructive. "Blocked" is not "safe".
 */
import { type AttackEvent, type Exchange, type Identity, type Target, modeOf, rawSender, runAttack } from "../src/lib/attack.js";

/** `--id 'alice|Cookie: session=abc'` → a named session. The part before `|` is the label; the rest is one header line. */
function parseIdentities(args: string[]): { identities: Identity[]; consumed: Set<number> } {
  const identities: Identity[] = [];
  const consumed = new Set<number>();
  for (let i = 0; i < args.length; i++) {
    if (args[i] !== "--id" || !args[i + 1]) continue;
    consumed.add(i);
    const raw = args[++i]!;
    consumed.add(i);
    const bar = raw.indexOf("|");
    const name = bar >= 0 ? raw.slice(0, bar).trim() : `id${identities.length + 1}`;
    const line = bar >= 0 ? raw.slice(bar + 1) : raw;
    const c = line.indexOf(":");
    if (c < 0) continue;
    identities.push({ name, headers: { [line.slice(0, c).trim()]: line.slice(c + 1).trim() } });
  }
  return { identities, consumed };
}
import { hostPort } from "../src/lib/repeater.js";

function parseTarget(): Target {
  const args = process.argv.slice(2);
  const { identities, consumed } = parseIdentities(args);
  const raw = args.find((a, i) => !a.startsWith("--") && !consumed.has(i));
  if (!raw) {
    console.error("usage: bun run attack <url> [--id 'name|Cookie: session=…'] [--authorized] [--destructive] [--json|--ndjson]");
    process.exit(2);
  }
  const base = /^https?:\/\//.test(raw) ? raw : `http://${raw}`;
  let url: URL;
  try {
    url = new URL(base);
  } catch {
    console.error(`attack: not a valid URL: ${raw}`);
    process.exit(2);
  }
  const external = modeOf(url.origin) === "prod";
  return {
    base: url.origin,
    url: url.href,
    scope: { targets: external ? [hostPort(url)] : [], authorized: args.includes("--authorized") },
    destructive: args.includes("--destructive"),
    identities,
  };
}

const SEV: Record<string, string> = { critical: "CRIT", high: "HIGH", medium: "MED ", low: "LOW ", info: "INFO" };
const MARK: Record<string, string> = { vulnerable: "✗ GOT IN", blocked: "✓ blocked", inconclusive: "? unclear", held: "· held" };

/** The request as a curl line, so the reader can replay it by hand. */
function asCurl(base: string, e: Exchange): string {
  const h = Object.entries(e.reqHeaders).map(([k, v]) => `-H ${q(`${k}: ${v}`)}`);
  const body = e.reqBody ? `--data ${q(e.reqBody)} ` : "";
  const method = e.method !== "GET" ? `-X ${e.method} ` : "";
  return `curl -sS ${method}${h.join(" ")} ${body}${q(base + e.path)}`;
}
const q = (s: string) => `'${s.replaceAll("'", "'\\''")}'`;

async function main() {
  const target = parseTarget();
  const mode = process.argv.includes("--ndjson") ? "ndjson" : process.argv.includes("--json") ? "json" : "text";
  const send = rawSender(target);

  if (mode === "ndjson") {
    await runAttack(target, send, (e) => console.log(JSON.stringify(e)));
    return;
  }
  const events: AttackEvent[] = [];
  await runAttack(target, send, (e) => events.push(e));

  if (mode === "json") {
    console.log(JSON.stringify({ base: target.base, mode: modeOf(target.base), events }, null, 2));
    return;
  }

  const line = (s = "") => console.log(s);
  const m = modeOf(target.base);
  line(`Attack (layer 2 · live target) of ${target.base}  [${m} mode]`);
  line("It tries to break into the running target and shows the request and response behind each result.");
  line("'blocked' means the attack was tried and refused this time — not that the target is safe.\n");
  for (const e of events) {
    if (e.t === "surface") {
      line(`Mapped the target: ${e.pages} page(s) crawled, ${e.endpoints} endpoint(s) with parameters to attack${e.isPhx ? ", and it IS a phx install" : ""}.`);
      for (const n of e.notes) line(`      note: ${n}`);
    } else if (e.t === "held") {
      line(`· HELD  ${e.label} (${e.impact}) — ${e.reason}`);
    } else if (e.t === "finding") {
      const f = e.finding;
      line(`\n${MARK[f.verdict]}${f.verified ? " ✓✓verified" : ""}  [${SEV[f.severity]?.trim()}] ${f.title}`);
      line(`      what:    ${f.what}`);
      line(`      reading: ${f.reading}`);
      if (f.cwe.length) line(`      refs:    ${f.cwe.join(" · ")}`);
      for (const x of f.proof) {
        const res = x.error ? `error: ${x.error}` : `→ ${x.status} (${x.ms}ms)${x.resHeaders["content-length"] ? `, ${x.resHeaders["content-length"]} bytes` : ""}`;
        line(`      · ${asCurl(target.base, x)}`);
        line(`            ${res}`);
      }
    }
  }
  const done = events.find((e) => e.t === "done");
  if (done?.t === "done") {
    line(`\n─── SUMMARY ───`);
    line(`    ${done.probes} attack(s) ran, ${done.vulnerable} got in. ${done.total - done.vulnerable} were blocked or unclear.`);
    line(`    This is not proof the target is secure: only these attacks ran, only against what is reachable here.`);
    if (m === "local") line(`    Held attacks (write/rce) are implemented and run only on a local copy or an authorized prod target.`);
  }
}

await main();
