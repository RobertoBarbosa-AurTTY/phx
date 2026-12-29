import "server-only";
import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PHX_DIR } from "./phx";

/** voice/phx_voice.py, kept running so the models load once, and closed after a while unused to give the memory back. */
type Reply = { id: number; text?: string; audio?: string; error?: string };
interface Worker {
  child: ChildProcessWithoutNullStreams;
  waiting: Map<number, { done: (r: Reply) => void; fail: (e: Error) => void }>;
  next: number;
  idle?: ReturnType<typeof setTimeout>;
}
const IDLE_MS = 10 * 60_000;
const shared = globalThis as typeof globalThis & { phxVoice?: Worker };

function start(): Worker {
  const python = join(PHX_DIR, "voice", ".venv", "bin", "python");
  if (!existsSync(python)) throw new Error("A voz não está instalada. Rode voice/setup.sh na pasta do phx.");
  const child = spawn(python, ["-I", join(PHX_DIR, "voice", "phx_voice.py")]);
  const worker: Worker = { child, waiting: new Map(), next: 1 };
  const over = () => {
    if (shared.phxVoice === worker) shared.phxVoice = undefined;
    for (const w of worker.waiting.values()) w.fail(new Error("O processo de voz parou."));
    worker.waiting.clear();
  };
  child.on("error", over);
  child.on("exit", over);
  child.stdin.on("error", over);
  child.stderr.on("data", (d) => console.error(`voice: ${d}`));
  createInterface({ input: child.stdout }).on("line", (line) => {
    const reply = JSON.parse(line) as Reply;
    worker.waiting.get(reply.id)?.done(reply);
    worker.waiting.delete(reply.id);
  });
  return worker;
}

export async function voice(request: { op: "warm" } | { op: "stt"; audio: string } | { op: "tts"; text: string }): Promise<Reply> {
  const worker = (shared.phxVoice ??= start());
  clearTimeout(worker.idle);
  worker.idle = setTimeout(() => worker.child.stdin.end(), IDLE_MS);
  const id = worker.next++;
  const reply = await new Promise<Reply>((done, fail) => {
    worker.waiting.set(id, { done, fail });
    worker.child.stdin.write(JSON.stringify({ ...request, id }) + "\n");
  });
  if (reply.error) throw new Error(reply.error);
  return reply;
}
