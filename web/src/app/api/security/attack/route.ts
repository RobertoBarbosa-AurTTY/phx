import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { Readable } from "node:stream";
import { refuse } from "@/lib/engine-client";

const fail = (error: string, status: number) => Response.json({ error }, { status });

/** scripts/attack.ts, whether the web runs from the repo root or from web/. */
function attackScript(): string | undefined {
  for (const base of [process.cwd(), dirname(process.cwd())]) {
    const p = join(/* turbopackIgnore: true */ base, "scripts", "attack.ts");
    if (existsSync(p)) return p;
  }
  return undefined;
}

/**
 * Runs the live attacker (src/lib/attack.ts) against a RUNNING target and streams its events, one JSON
 * line each, so the tab shows each attack and its proof as they happen. The scope is locked in the
 * engine: a loopback URL is a local copy (every attack); any other host runs only with `authorized`
 * (written authorization), and a write/rce attack also needs `destructive`. The flags come from the
 * page, but the engine refuses anything out of scope regardless, so they cannot widen it on their own.
 */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;

  const body = (await request.json().catch(() => null)) as { url?: string; authorized?: boolean; destructive?: boolean; identities?: { name?: string; header?: string }[] } | null;
  const url = typeof body?.url === "string" ? body.url.trim() : "";
  if (!url) return fail("Give a URL to attack.", 400);

  const script = attackScript();
  if (!script) return fail("The attack script was not found.", 500);

  const args = [script, url, "--ndjson"];
  if (body?.authorized) args.push("--authorized");
  if (body?.destructive) args.push("--destructive");
  // Logged-in sessions to test access control with: one header line each, passed as `--id 'name|Header: value'`.
  for (const id of body?.identities ?? []) {
    const header = (id?.header ?? "").trim();
    if (!header.includes(":")) continue;
    args.push("--id", `${(id?.name ?? "").trim() || "session"}|${header}`);
  }

  // Run phx's own attacker from the repo root (trusted bunfig); it only talks to the target over HTTP.
  const proc = spawn("bun", args, {
    cwd: dirname(dirname(script)),
    stdio: ["ignore", "pipe", "ignore"],
    env: { ...process.env, PATH: `${process.env.HOME}/.local/bin:${process.env.PATH}` },
  });
  const stream = Readable.toWeb(proc.stdout) as ReadableStream<Uint8Array>;
  return new Response(stream, { headers: { "content-type": "application/x-ndjson", "cache-control": "no-store" } });
}
