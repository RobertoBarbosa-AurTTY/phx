import { spawn } from "node:child_process";
import { existsSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { Readable } from "node:stream";
import { refuse } from "@/lib/engine-client";

const fail = (error: string, status: number) => Response.json({ error }, { status });

/** scripts/audit.ts, whether the web runs from the repo root or from web/. */
function auditScript(): string | undefined {
  for (const base of [process.cwd(), dirname(process.cwd())]) {
    const p = join(/* turbopackIgnore: true */ base, "scripts", "audit.ts");
    if (existsSync(p)) return p;
  }
  return undefined;
}

/**
 * Runs the read-only audit (gitleaks, osv-scanner, semgrep) on a folder and streams its events live,
 * one JSON line each, so the tab shows the tools working and the findings arriving. The scan only
 * reads files; it runs no code of the target. Default target: the user's home.
 */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;

  const body = (await request.json().catch(() => null)) as { cwd?: string } | null;
  const raw = typeof body?.cwd === "string" && body.cwd.trim() ? body.cwd.trim() : homedir();
  const dir = resolve(raw.startsWith("~") ? join(homedir(), raw.slice(1)) : isAbsolute(raw) ? raw : join(homedir(), raw));
  if (!existsSync(dir) || !statSync(dir).isDirectory()) return fail("This folder does not exist.", 404);

  const script = auditScript();
  if (!script) return fail("The audit script was not found.", 500);

  // Run phx's own audit from the repo root (trusted bunfig); the target folder is only read.
  const proc = spawn("bun", [script, dir, "--ndjson"], {
    cwd: dirname(dirname(script)),
    stdio: ["ignore", "pipe", "ignore"],
    env: { ...process.env, PATH: `${process.env.HOME}/.local/bin:${process.env.PATH}` },
  });
  const stream = Readable.toWeb(proc.stdout) as ReadableStream<Uint8Array>;
  return new Response(stream, { headers: { "content-type": "application/x-ndjson", "cache-control": "no-store" } });
}
