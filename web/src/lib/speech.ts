/** Pure text and audio helpers of the voice mode. */

/** An answer as it should be read aloud: no code, tables, links or Markdown marks. */
export function speakable(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?(```|$)/g, "\nO código está na tela.\n") // also a block still being written
    .replace(/^\s*\|.*$/gm, "")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\(?\b(library:[\w.-]+#p\d+|https?:\/\/[^\s)]+)\)?/g, "")
    .replace(/^\s*(#{1,6}|>|[-*+]|\d+\.)\s+/gm, "")
    .replace(/[*_`~]+/g, "")
    .replace(/[ \t]+/g, " ")
    .replace(/ ([.,;:!?])/g, "$1");
}

/** The sentences ready to be said. While the answer is still coming, the last piece waits. */
export function sentences(markdown: string, done: boolean): string[] {
  const parts = speakable(markdown).split(/(?<=[.!?…])\s+|\n+/);
  if (!done) parts.pop();
  return parts.map((p) => p.trim()).filter((p) => /[\p{L}\p{N}]/u.test(p));
}

/** What was heard never runs as a command: "/" and "!" at the start are phx's. */
export const spoken = (heard: string) => heard.trim().replace(/^[/!\s]+/, "");

interface Step {
  kind: string;
  name?: string;
  input?: Record<string, unknown>;
  status?: string;
}

/** What is being done right now, from the latest tool of this turn and the task list. */
export function progress(blocks: Step[], tasks: { content: string; status: string }[]): string {
  const step = blocks.slice(blocks.findLastIndex((b) => b.kind === "user") + 1).findLast((b) => b.kind === "tool");
  const todo = tasks.filter((t) => t.status !== "completed");
  const task = todo.find((t) => t.status === "in_progress");
  if (step && task) return todo.length === 1 ? `Falta só isso: ${task.content}.` : `Agora: ${task.content}. Faltam ${todo.length} passos.`;
  if (!step) return "Estou pensando no seu pedido.";
  if (step.status !== "running") return "Estou analisando o que acabei de ver.";

  const { name = "", input = {} } = step;
  const path = typeof input.file_path === "string" ? input.file_path : "";
  const file = path.split("/").pop()!.replace(/\.\w+$/, "").replace(/[-_]+/g, " ");
  const command = typeof input.command === "string" ? input.command : "";
  if (name === "Read") return `Agora estou lendo o arquivo ${file}.`;
  if (name === "Edit" || name === "Write") return `Agora estou alterando o arquivo ${file}.`;
  if (name === "Grep" || name === "Glob") return "Estou procurando no projeto.";
  if (name === "WebSearch" || name === "WebFetch") return "Estou pesquisando na internet.";
  if (name.startsWith("mcp__library__")) return "Estou consultando os seus livros.";
  if (name.startsWith("mcp__tickets__")) return "Estou registrando no ticket.";
  if (name === "Agent" || name === "Task") return "Pedi ajuda a outro agente, estou esperando a resposta.";
  if (name !== "Bash") return "Estou usando uma ferramenta.";
  if (/\b(test|pytest|vitest|jest)\b/.test(command)) return "Agora estou rodando os testes.";
  if (/\b(tsc|build|lint)\b/.test(command)) return "Estou conferindo se o código compila.";
  if (/\b(grep|rg|find|ls|cat|sed)\b/.test(command)) return "Estou procurando no projeto.";
  if (/\bgit\b/.test(command)) return "Estou olhando o histórico do projeto.";
  return "Estou rodando um comando.";
}

/** 16-bit mono WAV. */
export function encodeWav(chunks: Float32Array[], rate: number): Uint8Array {
  const length = chunks.reduce((n, c) => n + c.length, 0);
  const view = new DataView(new ArrayBuffer(44 + length * 2));
  const word = (at: number, text: string) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, 36 + length * 2, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, length * 2, true);
  let at = 44;
  for (const chunk of chunks) for (const s of chunk) (view.setInt16(at, Math.max(-1, Math.min(1, s)) * 0x7fff, true), (at += 2));
  return new Uint8Array(view.buffer);
}
