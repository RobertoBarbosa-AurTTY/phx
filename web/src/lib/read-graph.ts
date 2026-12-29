import "server-only";
import { execFile } from "node:child_process";
import { stat } from "node:fs/promises";
import { dirname, join } from "node:path";
import { promisify } from "node:util";
import type { Graph } from "./graph";
import { fromPhx, PHX_DIR } from "./phx";

let last: { key: string; graph: Promise<Graph> } | undefined;

/** Takes about two seconds, so it is kept until the books or the tests change. */
export async function readGraph(): Promise<Graph> {
  const index = await fromPhx<string>(["lib/knowledge.ts"], "m.knowledgeIndexPath()");
  const evals = join(dirname(index), "evals.jsonl");
  const script = join(process.cwd(), "scripts", "knowledge_graph.py");
  const times = await Promise.all([index, evals, script].map((f) => stat(/* turbopackIgnore: true */ f).then((s) => s.mtimeMs, () => 0)));
  if (!times[0]) return { nodes: [], tree: [], same: [] };
  const key = `${index}:${times.join(":")}`;
  if (last?.key !== key) {
    const python = join(PHX_DIR, "knowledge", ".venv", "bin", "python");
    const graph = promisify(execFile)(python, [script, index, evals], { timeout: 60_000, maxBuffer: 64 << 20 }).then((r) => JSON.parse(r.stdout) as Graph);
    last = { key, graph };
    graph.catch(() => (last = undefined)); // a failure is tried again next time
  }
  return last.graph;
}
