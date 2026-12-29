import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { configPath } from "./paths.js";

export interface Redaction {
  text: string;
  count: number;
}

interface Rule {
  re: RegExp;
  to: string | ((...m: string[]) => string);
}

/** The two check digits of a CPF (11 digits) or CNPJ (14): tells one written without dots from any other number. */
function isDocument(digits: string): boolean {
  if (/^(\d)\1+$/.test(digits)) return false;
  const top = digits.length === 11 ? 11 : 9; // the highest weight: CPF counts 11..2, CNPJ restarts at 9
  return [digits.length - 2, digits.length - 1].every((n) => {
    let sum = 0;
    for (let k = 0; k < n; k++) sum += Number(digits[k]) * (((n - 1 - k) % (top - 1)) + 2);
    return Number(digits[n]) === ((sum * 10) % 11) % 10;
  });
}

const NAMES = "password|passwd|pwd|senha|secret|token|api[_-]?key|access[_-]?key|secret[_-]?key|private[_-]?key";

/** Code that only reads a secret: there is no value there to hide. */
const READS = "(?:process\\.env|import\\.meta|os\\.(?:environ|getenv)|Bun\\.env)\\b";

// Repetitions before a fixed text are bounded (or left out): without a limit, a long paste would freeze the chat.
// Names never start right after ‹, which would mask the marks left by the rules above them.
// Order matters: specific secrets before the generic key/value rules.
const RULES: Rule[] = [
  // Pasted without its end, only the key's own lines go: what the user wrote below stays.
  { re: /-----BEGIN [A-Z ]*PRIVATE KEY-----(?:[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----|(?:\s*[\w+/=]{16,})*)/g, to: "‹PRIVATE_KEY›" },
  { re: /\beyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]{8,}/g, to: "‹JWT›" },
  { re: /\b(authorization["']?\s*[:=]\s*["']?)(bearer|basic|token)\s+[\w.~+/=-]{8,}/gi, to: (_m, key, kind) => `${key}${kind} ‹TOKEN›` },
  { re: /\b(Bearer|Basic|Token)\s+[\w.~+/=-]{8,}/g, to: (_m, kind) => `${kind} ‹TOKEN›` },
  {
    re: /\b(sk-[\w-]{20,}|[sr]k_(?:live|test)_\w{16,}|gh[pousr]_\w{20,}|github_pat_\w{20,}|npm_\w{30,}|nvapi-[\w-]{20,}|xox[abpr]-[\w-]{10,}|AKIA[0-9A-Z]{16}|AIza[\w-]{35}|glpat-[\w-]{20,})/g,
    to: "‹KEY›",
  },
  // Up to the last @: a password may have one.
  { re: /\b([a-z][a-z0-9+.-]{0,20}:\/\/)([^:\s/@"'`]*):([^\s/"'`]+)@/gi, to: (_m, scheme, user) => `${scheme}${user}:‹PASSWORD›@` },
  { re: /\b((?:set-)?cookie["']?\s*:\s*["']?)[^\s=;"']+=[^\n"']+/gi, to: (_m, key) => `${key}‹SECRET›` },
  // A quoted value goes whole, under any name that ends like a secret's: dbPassword: "…".
  {
    re: new RegExp(`((?<!‹)(?:${NAMES})["']?\\s*[:=]\\s*)(["'])(?!(?:Bearer|Basic|Token)\\b|‹)(?:(?!\\2)[^\\n\\\\]|\\\\.){3,}\\2`, "gi"),
    to: (_m, key, q) => `${key}${q}‹SECRET›${q}`,
  },
  // DB_PASSWORD=…
  {
    re: new RegExp(`((?<![A-Za-z‹])(?:PASSWORD|PASSWD|PWD|PASS|SENHA|SECRET|TOKEN|API_?KEY|KEY)\\s*[:=][ \\t]*)(?![\\s"'‹]|${READS})([^\\s"',;}]{3,})`, "g"),
    to: (_m, key) => `${key}‹SECRET›`,
  },
  {
    re: new RegExp(
      `(["']?(?<!‹)\\b(?:password|passwd|pwd|senha|secret|client_secret|token|access_token|refresh_token|api[_-]?key|access[_-]?key|authorization|cookie|set-cookie)\\b["']?\\s*[:=][ \\t]*)(["']?)(?!(?:Bearer|Basic|Token)\\b|‹|${READS})([^"'\\s,;}]{3,})\\2`,
      "gi",
    ),
    to: (_m, key, q) => `${key}${q}‹SECRET›${q}`,
  },
  // "a senha é abc123": only with a digit, so "a senha é inválida" stays.
  { re: /\b((?:senha|password|token)\s+(?:é|eh|is)\s+)(?=\S*\d)[^\s‹]{4,}/gi, to: (_m, key) => `${key}‹SECRET›` },
  {
    re: /(["']?\b(?:cpf|cnpj|rg|telefone|phone|celular|whatsapp|email|e-mail)\b["']?\s*[:=]\s*)(["']?)([^"',;}]{3,}?)\2(?=[\s,;}]|$)/gi,
    to: (_m, key, q) => `${key}${q}‹PERSONAL_DATA›${q}`,
  },
  { re: /\b\d{3}\.\d{3}\.\d{3}-\d{2}\b/g, to: "‹CPF›" },
  { re: /\b[\dA-Z]{2}\.[\dA-Z]{3}\.[\dA-Z]{3}\/[\dA-Z]{4}-\d{2}\b/g, to: "‹CNPJ›" }, // new ones may have letters
  { re: /\b(cpf|cnpj)(\s+(?:\S{1,3}\s+)?)(?:\d{11}|\d{14})\b/gi, to: (_m, kind, gap) => `${kind}${gap}‹${kind!.toUpperCase()}›` },
  { re: /\b(?:\d{9}-?\d{2}|\d{12}-?\d{2})\b/g, to: (m) => (isDocument(m!.replace("-", "")) ? (m!.replace("-", "").length === 11 ? "‹CPF›" : "‹CNPJ›") : m!) },
  { re: /\b[\w.+-]{1,64}@[\w-]+(?:\.[\w-]+)*\.[a-z]{2,}\b/gi, to: "‹EMAIL›" },
  {
    re: /(?:\+55\s?)?\(\d{2}\)\s?(?:9\s?)?\d{4}[-\s]?\d{4}\b|\+55\s?\d{2}\s?(?:9\s?)?\d{4}[-\s]?\d{4}\b|\b\d{2}\s9\s?\d{4}-\d{4}\b/g,
    to: "‹PHONE›",
  },
  // Addresses of a private network: servers of the company or of the house. 127.0.0.1 stays.
  { re: /(?<![\d.])(?:10\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])|192\.168)\.\d{1,3}\.\d{1,3}(?!\.?\d)/g, to: "‹IP›" },
];

/** The user's own terms (company, clients, systems, domains). On this computer only: neither synced nor in the repository. */
export const termsFile = () => configPath("mask.txt");
const TERMS_HELP = `# Names that must not leave this computer: company, clients, people, systems, domains.
# One per line, in any case. The whole word around it goes: "acme" also hides api.acme.com.br.
# A line may be a regular expression. Lines with # are comments.
`;
/** The file, made with its explanation if it is not there. */
export function openTermsFile(): string {
  const file = termsFile();
  if (!existsSync(file)) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, TERMS_HELP, { mode: 0o600 });
  }
  return file;
}

let termsCache: { stamp: string; terms: RegExp[] } = { stamp: "", terms: [] };
function internalTerms(): RegExp[] {
  // The second is where the triage MCP, now gone, kept them.
  const file = [termsFile(), join(homedir(), ".config/triage/mask.txt")].find((f) => existsSync(f));
  if (!file) return [];
  const stamp = `${file}:${safeMtime(file)}`;
  if (termsCache.stamp === stamp) return termsCache.terms;
  // Bounded: without a limit, one long word would freeze the chat.
  const around = (term: string) => new RegExp(`[\\w.-]{0,64}(?:${term})[\\w.-]{0,64}`, "gi");
  const terms = readFileSync(file, "utf8").split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("#")).map((l) => {
    try {
      if (!new RegExp(l).test("")) return around(l);
    } catch {}
    return around(l.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")); // not a regular expression, or one that matches anything: as written
  });
  termsCache = { stamp, terms };
  return terms;
}

/** Whether the word at `at` is the path of a file that exists: hidden, the model could not open it, and it sees the folder anyway. */
function inPath(text: string, at: number, cwd: string): boolean {
  const start = text.slice(0, at).search(/[^\s"'`()]*$/);
  const word = text.slice(start).match(/^[^\s"'`()]*/)![0].replace(/^@/, "").replace(/(?::\d+)*[.,;:]?$/, "");
  return word.includes("/") && !word.includes("://") && existsSync(resolve(cwd, word.replace(/^~(?=\/)/, homedir())));
}

/** Values typed in the /secret popup: kept only in memory and masked wherever they show up. */
const secrets = new Map<string, string>();

export function addSecret(name: string, value: string): void {
  secrets.set(value, name);
}

const envCache = new Map<string, { stamp: string; values: [string, string][] }>();

/** Values from the project's .env files, longest first, so they can be masked wherever they show up. */
function envValues(cwd: string): [string, string][] {
  let files: string[] = [];
  try {
    files = readdirSync(cwd).filter((f) => /^\.env(\.|$)/.test(f) && !f.endsWith(".example") && !f.endsWith(".sample"));
  } catch {
    return [];
  }
  const stamp = files.map((f) => `${f}:${safeMtime(join(cwd, f))}`).join("|");
  const hit = envCache.get(cwd);
  if (hit && hit.stamp === stamp) return hit.values;
  const values: [string, string][] = [];
  for (const f of files) {
    let text = "";
    try {
      text = readFileSync(join(cwd, f), "utf8");
    } catch {
      continue;
    }
    for (const line of text.split("\n")) {
      const m = line.match(/^\s*(?:export\s+)?([A-Za-z_][\w.]*)\s*=\s*(.*)$/);
      if (!m) continue;
      const value = m[2]!.trim().replace(/^(['"])(.*)\1$/, "$2");
      // Short or obvious values (ports, true, localhost) would mask half the log.
      if (value.length < 6 || /^(true|false|null|localhost|development|production|test|\d+)$/i.test(value)) continue;
      values.push([value, m[1]!]);
    }
  }
  values.sort((a, b) => b[0].length - a[0].length);
  envCache.set(cwd, { stamp, values });
  return values;
}

function safeMtime(p: string): number {
  try {
    return statSync(p).mtimeMs;
  } catch {
    return 0;
  }
}

/**
 * Masks secrets, personal data (LGPD) and the user's own terms before text leaves the machine. `keepPaths`: a term inside the
 * path of a file that exists stays; only for the model of the tab, which works in that folder.
 */
export function redact(text: string, cwd: string, keepPaths = false): Redaction {
  let out = text;
  let count = 0;
  // Longest first, like the .env values: one secret may contain another.
  for (const [value, name] of [...secrets].sort((a, b) => b[0].length - a[0].length)) {
    if (!out.includes(value)) continue;
    const parts = out.split(value);
    count += parts.length - 1;
    out = parts.join(`‹SECRET:${name}›`);
  }
  for (const [value, name] of envValues(cwd)) {
    if (!out.includes(value)) continue;
    const parts = out.split(value);
    count += parts.length - 1;
    out = parts.join(`‹ENV:${name}›`);
  }
  for (const rule of RULES) {
    out = out.replace(rule.re, (...m: string[]) => {
      const masked = typeof rule.to === "string" ? rule.to : rule.to(...m);
      if (masked !== m[0]) count++;
      return masked;
    });
  }
  for (const re of internalTerms())
    out = out.replace(re, (m: string, at: number, whole: string) => {
      if (keepPaths && inPath(whole, at, cwd)) return m;
      count++;
      return "‹INTERNAL›";
    });
  return { text: out, count };
}
