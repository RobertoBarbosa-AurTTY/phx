import { describe, expect, test } from "bun:test";
import { TASK_TYPES } from "../lib/learning.js";
import { passes, sandboxAvailable, TASKS } from "./tasks.js";

/** A right and a wrong answer for every task: a grader that takes the wrong one, or refuses the right one, measures nothing. */
const ANSWERS: Record<string, { right: string; wrong: string }> = {
  "code-duration": {
    right: "```ts\nexport function parseDuration(text: string): number {\n  const m = /^\\s*(?:(\\d+)d)?\\s*(?:(\\d+)h)?\\s*(?:(\\d+)m)?\\s*(?:(\\d+)s)?\\s*$/.exec(text);\n  if (!m || !m.slice(1).some(Boolean)) throw new Error('bad');\n  const [d, h, mi, s] = m.slice(1).map((x) => Number(x ?? 0)) as [number, number, number, number];\n  return d * 86400 + h * 3600 + mi * 60 + s;\n}\n```",
    wrong: "```ts\nfunction parseDuration(text: string) { return parseInt(text) * 60; }\n```",
  },
  "code-merge-ranges": {
    right: "```ts\nfunction mergeRanges(r: [number, number][]): [number, number][] {\n  const out: [number, number][] = [];\n  for (const [a, b] of [...r].sort((x, y) => x[0] - y[0])) {\n    const last = out.at(-1);\n    if (last && a <= last[1]) last[1] = Math.max(last[1], b);\n    else out.push([a, b]);\n  }\n  return out;\n}\n```",
    wrong: "```ts\nfunction mergeRanges(r) { return r.sort((a, b) => a[0] - b[0]); }\n```",
  },
  "summary-incident": {
    right: "Um relatório novo esgotou as conexões do Postgres e deixou os pedidos lentos por 45 minutos. Desligá-lo resolveu; ele voltou usando uma única conexão.",
    wrong: "Um deploy do frete causou lentidão por 45 minutos e foi revertido.",
  },
  "summary-decision": {
    right: "Usaremos uma tabela no Postgres como fila, em vez de Kafka ou RabbitMQ, porque o volume é de só 200 mensagens por dia.",
    wrong: "Escolhemos o Kafka porque já existe na empresa.",
  },
  "extract-order": {
    right: '```json\n{"pedido":"PX-4471","itens":[{"produto":"martelo","quantidade":2},{"produto":"trena","quantidade":10}],"total":1249.90,"entrega":"2026-03-07"}\n```',
    wrong: '{"pedido":"PX-4471","itens":[{"produto":"martelo","quantidade":3},{"produto":"trena","quantidade":10}],"total":1380,"entrega":"2026-03-03"}',
  },
  "extract-log": {
    right: '[{"id":"c33","erro":"ETIMEDOUT"},{"id":"e51","erro":"ENOSPC"}]',
    wrong: '[{"id":"a17","erro":"ETIMEDOUT"},{"id":"c33","erro":"ECONNREFUSED"}]',
  },
  "reason-queue": { right: "Sobram 400 às 9h20.\n**RESPOSTA: 09h26**", wrong: "RESPOSTA: 10h00" },
  "reason-schedule": { right: "D, B, A, C.\nRESPOSTA: quinta-feira", wrong: "RESPOSTA: terça" },
  "books-lsm": {
    right: "As escritas vão para uma memtable em memória e depois para SSTables; a compactação as mescla. library:designing-data-intensive-applications#p103",
    wrong: "As escritas vão para a memtable em memória e SSTables com compactação. library:designing-data-intensive-applications#p300",
  },
  "books-closure": {
    right: "É a closure: a função guarda o escopo onde foi definida. library:javascript-the-definitive-guide-7e#p378",
    wrong: "É o hoisting. library:javascript-the-definitive-guide-7e#p378",
  },
};

describe("fixed tasks", () => {
  test("two of each kind, all with sample answers", () => {
    for (const t of TASK_TYPES) expect(TASKS.filter((x) => x.type === t)).toHaveLength(2);
    expect(Object.keys(ANSWERS).sort()).toEqual(TASKS.map((t) => t.id).sort());
  });
  for (const t of TASKS) {
    test.skipIf(t.type === "code" && !sandboxAvailable())(`${t.id}: takes the right answer, refuses the wrong and the empty one`, () => {
      expect(t.check(ANSWERS[t.id]!.right)).toBe(true);
      expect(t.check(ANSWERS[t.id]!.wrong)).toBe(false);
      expect(t.check("")).toBe(false);
    });
  }
  test.skipIf(!sandboxAvailable())("a model's code sees neither the home folder nor the network, and cannot fake a pass", () => {
    const home = JSON.stringify(process.env.HOME);
    expect(passes(`const fs = require("node:fs");`, `eq(fs.existsSync(${home}), false);`)).toBe(true);
    expect(passes("", `let up = true; try { await fetch("http://1.1.1.1", { signal: AbortSignal.timeout(1500) }); } catch { up = false; } eq(up, false);`)).toBe(true);
    expect(passes("process.exit(0);", "eq(1, 2);")).toBe(false);
  });
});
