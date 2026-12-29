/**
 * The fixed tasks behind the learning panel. Each one is graded by a rule, never by opinion, so two
 * weeks can be compared. Changing, adding or removing a task changes the ruler: bump TASK_SET, and
 * the curve starts again.
 */
import { spawnSync } from "node:child_process";
import type { TaskType } from "../lib/learning.js";

export const TASK_SET = 1;

export interface Task {
  id: string;
  type: TaskType;
  prompt: string;
  /** Books only: what to search in the library; the passages found go into the prompt. */
  search?: string;
  check: (answer: string) => boolean;
}

/** The first fenced block, or the whole answer without one. */
export const codeOf = (answer: string) => /```[\w-]*\n([\s\S]*?)```/.exec(answer)?.[1] ?? answer;

export function jsonOf(answer: string): unknown {
  const text = codeOf(answer);
  const from = text.search(/[[{]/);
  const to = Math.max(text.lastIndexOf("}"), text.lastIndexOf("]"));
  try {
    return JSON.parse(text.slice(from, to + 1));
  } catch {
    return undefined;
  }
}

export const sandboxAvailable = () => spawnSync("bwrap", ["--version"], { stdio: "ignore" }).status === 0;

/**
 * Runs a model's code plus our assertions in bubblewrap: no network, no home folder, a read-only
 * system and 10 s. The code comes from a model, so it never runs outside of it.
 */
export function passes(code: string, assertions: string): boolean {
  const secret = crypto.randomUUID();
  const program = `${code.replace(/^\s*export\s+(default\s+)?/gm, "")}\n;{\nconst eq = (a, b) => { if (!Bun.deepEquals(a, b)) { process.exit(1); } };\n${assertions}\nconsole.log("${secret}");\n}`;
  const r = spawnSync(
    "bwrap",
    [
      "--ro-bind", "/usr", "/usr", "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64", "--symlink", "usr/bin", "/bin",
      "--ro-bind", process.execPath, "/run/bun", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
      "--unshare-all", "--die-with-parent", "--clearenv", "--setenv", "HOME", "/tmp", "--chdir", "/tmp",
      "/run/bun", "run", "-",
    ],
    { input: program, encoding: "utf8", timeout: 10_000, killSignal: "SIGKILL", maxBuffer: 1 << 20 },
  );
  return r.status === 0 && r.stdout.includes(secret);
}

const words = (t: string) => t.trim().split(/\s+/).length;
const has = (t: string, ...all: RegExp[]) => all.every((r) => r.test(t));
const final = (t: string) => [...t.matchAll(/RESPOSTA:\s*\**\s*([^\n*]+)/gi)].at(-1)?.[1]?.trim().replace(/\.$/, "").toLowerCase();
/** Cites a right page (one page of tolerance, as the retrieval eval). */
const cites = (t: string, slug: string, from: number, to: number) =>
  [...t.matchAll(/library:([\w.-]+)#p(\d+)/g)].some((m) => m[1] === slug && Number(m[2]) >= from - 1 && Number(m[2]) <= to + 1);

export const TASKS: Task[] = [
  {
    id: "code-duration",
    type: "code",
    prompt:
      "Escreva em TypeScript a função `parseDuration(text: string): number`, que converte durações como \"1h30m\", \"45s\", \"2d\" ou \"1h 5s\" em segundos. Unidades: d, h, m, s, sempre nessa ordem e cada uma no máximo uma vez. Espaços entre as partes são aceitos. Qualquer outro texto, inclusive vazio, lança um Error. Responda só com um bloco de código, sem exemplos de uso.",
    check: (a) =>
      passes(
        codeOf(a),
        `eq(parseDuration("1h30m"), 5400); eq(parseDuration("45s"), 45); eq(parseDuration("2d"), 172800); eq(parseDuration("1h 5s"), 3605);
         for (const bad of ["", "  ", "abc", "10", "5m1h", "1h1h", "1x"]) { let threw = false; try { parseDuration(bad); } catch { threw = true; } eq(threw, true); }`,
      ),
  },
  {
    id: "code-merge-ranges",
    type: "code",
    prompt:
      "Escreva em TypeScript a função `mergeRanges(ranges: [number, number][]): [number, number][]`, que une intervalos fechados que se sobrepõem ou se tocam (ex.: [1,3] e [3,5] viram [1,5]) e devolve o resultado ordenado. A entrada pode vir fora de ordem e não pode ser modificada. Responda só com um bloco de código, sem exemplos de uso.",
    check: (a) =>
      passes(
        codeOf(a),
        `eq(mergeRanges([]), []); eq(mergeRanges([[1,3],[3,5]]), [[1,5]]); eq(mergeRanges([[8,9],[1,4],[2,3]]), [[1,4],[8,9]]); eq(mergeRanges([[1,2],[4,5]]), [[1,2],[4,5]]);
         const input = [[5,6],[1,2],[2,5]]; const copy = structuredClone(input); eq(mergeRanges(input), [[1,6]]); eq(input, copy);`,
      ),
  },
  {
    id: "summary-incident",
    type: "summary",
    prompt:
      "Resuma o incidente em no máximo 40 palavras. O resumo precisa dizer a causa, a duração e a correção.\n\nÀs 14h10 os alertas de latência do serviço de pedidos dispararam. A equipe suspeitou primeiro da rede, depois de um deploy do serviço de frete feito de manhã, que foi revertido sem efeito. Às 14h40 alguém notou que o pool de conexões do Postgres estava esgotado: um relatório novo abria uma conexão por linha e não fechava nenhuma. O relatório foi desligado às 14h52 e a latência voltou ao normal às 14h55, 45 minutos depois do início. No dia seguinte o relatório voltou, usando uma única conexão.",
    check: (a) => words(a) <= 40 && has(a, /conex/i, /relat[óo]rio/i, /45\s*(min|m\b)|14h10.{0,20}14h55/i, /deslig|desativ|única|uma só|paus|remov/i),
  },
  {
    id: "summary-decision",
    type: "summary",
    prompt:
      "Resuma a decisão em uma única frase de no máximo 30 palavras. Diga o que foi escolhido, o que foi recusado e o motivo principal.\n\nNa reunião de terça discutimos a fila do novo serviço de notificações. O Kafka foi defendido por já existir na empresa, mas exigiria um time para operar. O RabbitMQ agradou pela simplicidade. No fim, como o volume é de só 200 mensagens por dia e já temos Postgres, vamos usar uma tabela no Postgres como fila, e revisar se passar de 50 mil por dia.",
    check: (a) => words(a) <= 30 && has(a, /postgres/i, /kafka/i, /rabbit/i, /volume|200|poucas|baix/i),
  },
  {
    id: "extract-order",
    type: "extraction",
    prompt:
      'Extraia os dados do e-mail e responda só com JSON, neste formato: {"pedido": string, "itens": [{"produto": string, "quantidade": number}], "total": number, "entrega": "aaaa-mm-dd"}. Use os nomes dos produtos em minúsculas e no singular.\n\nOlá! Confirmando o pedido PX-4471: pedi três martelos e depois mudei para 2 martelos, mais 10 trenas. O total com desconto ficou em R$ 1.249,90 (era R$ 1.380,00). A entrega, que seria dia 3, ficou para 7 de março de 2026.',
    check: (a) =>
      Bun.deepEquals(jsonOf(a), { pedido: "PX-4471", itens: [{ produto: "martelo", quantidade: 2 }, { produto: "trena", quantidade: 10 }], total: 1249.9, entrega: "2026-03-07" }),
  },
  {
    id: "extract-log",
    type: "extraction",
    prompt:
      'Do log abaixo, liste só as falhas definitivas (que não tiveram sucesso depois). Responda só com JSON: [{"id": string, "erro": string}], na ordem em que aparecem, com o código do erro exatamente como está no log.\n\n10:01 job=a17 status=error code=ETIMEDOUT\n10:01 job=b02 status=ok\n10:02 job=a17 status=ok\n10:03 job=c33 status=error code=ECONNREFUSED\n10:04 job=d08 status=error code=EPIPE\n10:05 job=c33 status=error code=ETIMEDOUT\n10:06 job=d08 status=ok\n10:07 job=e51 status=error code=ENOSPC\n\nSe um job falhou mais de uma vez, use o último erro e a posição da primeira falha.',
    check: (a) => Bun.deepEquals(jsonOf(a), [{ id: "c33", erro: "ETIMEDOUT" }, { id: "e51", erro: "ENOSPC" }]),
  },
  {
    id: "reason-queue",
    type: "reasoning",
    prompt:
      "Uma fila recebe 90 mensagens por minuto. Cada worker processa 25 por minuto. Às 9h a fila tem 600 mensagens paradas e há 4 workers. Às 9h20 entram mais 2 workers. Em que horário a fila zera? Pense passo a passo e termine com uma linha no formato `RESPOSTA: HHhMM`.",
    // 100-90 = 10/min for 20 min leaves 400; then 150-90 = 60/min: 6 min 40 s, so within 9h26.
    check: (a) => /^0?9(h|:)2[67]\b/.test(final(a) ?? ""),
  },
  {
    id: "reason-schedule",
    type: "reasoning",
    prompt:
      "Quatro deploys (A, B, C, D) acontecem um por dia, de segunda a quinta. C é logo no dia seguinte ao de A. B não é na segunda nem na quinta. D é antes de B. Em que dia é o deploy C? Pense passo a passo e termine com uma linha no formato `RESPOSTA: dia`.",
    // D first, B after it; A and C are neighbours: D B A C is the only order.
    check: (a) => /^quinta/.test(final(a) ?? ""),
  },
  {
    id: "books-lsm",
    type: "books",
    search: "como funciona uma LSM-tree com SSTables e compactação",
    prompt: "Usando só os trechos acima, explique em até 4 frases como uma LSM-tree grava e compacta dados. Cite o trecho usado exatamente como aparece, no formato library:<slug>#p<página>.",
    check: (a) => cites(a, "designing-data-intensive-applications", 101, 106) && has(a, /mem[óo]ria|memtable/i, /sstable/i, /compact|merge|mescl/i),
  },
  {
    id: "books-closure",
    type: "books",
    search: "por que uma função interna ainda enxerga as variáveis da função externa depois que ela retornou",
    prompt: "Usando só os trechos acima, explique em até 4 frases por que uma função interna ainda enxerga as variáveis da função externa depois que ela retornou, e dê o nome desse mecanismo. Cite o trecho usado exatamente como aparece, no formato library:<slug>#p<página>.",
    check: (a) => cites(a, "javascript-the-definitive-guide-7e", 377, 385) && has(a, /closure|fechamento/i, /escopo|scope/i),
  },
];
