/**
 * Turns the raw findings of the audit into a report a person can act on: what each thing is, when it
 * really affects this project, what to do and how to confirm it. Many findings are one piece of work (six
 * advisories of a package are one update), so they are grouped into topics, sorted by what to do first.
 *
 * Nothing here is guessed and no model is called: the text comes from the advisory, from the tool's own
 * rule, or from the short glossary below, and every topic says WHY it was placed where it is.
 */
import { type Finding, type Severity, SEVERITY_ORDER } from "./security.js";

export type Priority = "fix" | "check" | "last";
export const PRIORITY_LABEL: Record<Priority, string> = { fix: "Fix first", check: "Confirm in the code", last: "Look at last" };

export interface Topic {
  id: string;
  priority: Priority;
  /** Why it is in that priority: the reader can disagree. */
  because: string;
  severity: Severity;
  title: string;
  /** What it is and what an attacker gets from it. */
  what: string;
  /** What to do about it. */
  fix: string;
  /** The question that tells a real flaw from a false alarm. */
  confirm: string;
  findings: Finding[];
}
export interface Report {
  dir: string;
  /** One paragraph to read before anything else. */
  summary: string;
  topics: Topic[];
}

interface Weakness {
  title: string;
  what: string;
  fix: string;
  confirm: string;
}
const SECRET: Weakness = {
  title: "Password or key written in the code",
  what: "Whoever can read the repository can use the key. If it is real, it must be treated as leaked, even in a private repository.",
  fix: "Revoke the key where it was created and make a new one, kept outside the code (environment variable or a vault). Deleting the line is not enough: the value stays in the git history.",
  confirm: "Is the value real, or an invented example? If it was ever real, revoke it even if it is old.",
};
/** By rule when the text only fits that rule, or by CWE number. What is not here uses the tool's own message. */
const GLOSSARY: Record<string, Weakness> = {
  "798": SECRET,
  "89": {
    title: "SQL built by joining text",
    what: "If text from outside goes into the query, an attacker can change the query and read, alter or delete data in the database (SQL injection).",
    fix: "Send the values as parameters (? or :name), never inside the text. Names of tables and columns cannot be parameters: accept only those of a fixed list.",
    confirm: "What is joined into the query? If it is only '?' marks or fixed names, it is a false alarm. If any part comes from a request, a file or a user, it is real.",
  },
  "79": {
    title: "Text from outside written into the page",
    what: "An attacker can make their script run in another person's browser, with that person's session (XSS).",
    fix: "Let the template or framework escape the value; if it must be HTML, clean it with a sanitizer first.",
    confirm: "Can someone else choose this text? Send <b>test</b> on a local copy: if it shows in bold, it is real.",
  },
  "22": {
    title: "File path built from a variable",
    what: "If the variable comes from outside, '../' in it can reach files out of the intended folder (path traversal).",
    fix: "Resolve the full path and refuse it when it is not inside the allowed folder.",
    confirm: "Who chooses the value? In a script that you run yourself, with your own names, there is no attacker. In a route that receives it from a request, it is real until it is checked.",
  },
  "78": {
    title: "System command built from a variable",
    what: "If text from outside reaches the command, an attacker runs any program on the machine.",
    fix: "Call the program with a list of arguments, without a shell.",
    confirm: "Does it go through a shell, and can anything from outside reach the text?",
  },
  "95": {
    title: "Text executed as code",
    what: "If text from outside gets here, the attacker runs code inside the application.",
    fix: "Replace the eval with a parser or a fixed table of options.",
    confirm: "Can any part of the text come from outside the program?",
  },
  "502": {
    title: "Unsafe reading of serialized data",
    what: "Some formats run code while they are read: a crafted file or message takes over the process.",
    fix: "Use a data-only format, such as JSON, or the safe loader of the library.",
    confirm: "Where does the data come from? If only this program writes it, in a place that only it can change, the risk is small.",
  },
  "918": {
    title: "Server calls an address chosen by a variable",
    what: "An attacker can make the server open internal addresses that they cannot reach themselves (SSRF).",
    fix: "Accept only addresses of a fixed list, and check again after redirects.",
    confirm: "Can someone outside choose the address?",
  },
  "dynamic-urllib-use-detected": {
    title: "Address opened from a variable",
    what: "urllib also opens file://: whoever chooses the address could read files of the machine.",
    fix: "Check that the address starts with http:// or https:// before opening it.",
    confirm: "Where does the address come from? Fixed in the code or in your own configuration, there is no attacker.",
  },
  "detect-non-literal-regexp": {
    title: "Regular expression built from a variable",
    what: "A malicious pattern can freeze the process while it is evaluated, and nobody else is served (ReDoS).",
    fix: "Use a fixed pattern, or escape the variable before putting it in the pattern.",
    confirm: "Who chooses the text of the pattern? If it comes from a constant of the code, it is a false alarm.",
  },
  "gcm-no-tag-length": {
    title: "Encryption with a missing check",
    what: "The data is encrypted, but part of the verification is left to the default. In AES-GCM, accepting a short tag makes it easier to forge a message.",
    fix: "State the tag length ({ authTagLength: 16 }) when creating the decipher, and refuse a tag of another size.",
    confirm: "Can someone else change the encrypted text before it is read? Is the size of the tag checked anywhere before?",
  },
  "319": {
    title: "Request without encryption (http://)",
    what: "Whoever is on the network path can read and change what goes through, including passwords.",
    fix: "Use https://.",
    confirm: "Does the request leave the machine? To localhost or a local socket, it does not matter.",
  },
  "wildcard-postmessage-configuration": {
    title: "Message sent to any site",
    what: "postMessage with '*' delivers the message to whatever page is in that window, even one that you did not expect.",
    fix: "Put the exact origin in place of '*'.",
    confirm: "Does the message carry something private? A command such as 'pause the video' does not leak anything.",
  },
  "incomplete-sanitization": {
    title: "Replaces only the first occurrence",
    what: "replace() with a text changes only the first match. If it is there to clean dangerous characters, the second one gets through.",
    fix: "Use replaceAll(), or a regular expression with the g flag.",
    confirm: "Is this replacement a protection, or just formatting?",
  },
  "unsafe-formatstring": {
    title: "Variable in the text of a log",
    what: "Someone who controls the value can forge or confuse lines of the log. It gives no access to the system.",
    fix: "Use a fixed text as the first argument and pass the values after it.",
    confirm: "Does the value come from outside, and does someone rely on this log?",
  },
};
GLOSSARY["94"] = GLOSSARY["95"]!;

const cweOf = (f: Finding) => f.refs.map((r) => /^CWE-(\d+)/.exec(r)?.[1]).find(Boolean) ?? "";
export const isSecret = (f: Finding) => f.scanner === "secrets" || cweOf(f) === "798";
export const inTest = (f: Finding) => /(^|\/)(tests?|__tests__|spec|e2e|fixtures?|__mocks__)\/|[._](test|spec)\.\w+$|(^|\/)test_[^/]+\.py$/i.test(f.file ?? "");

const parts = (v: string) => v.replace(/^v/, "").split(/[.+-]/).map((n) => Number.parseInt(n, 10) || 0);
/** Compares the numbers of two versions, enough to pick the fix of the line in use. */
export function compareVersions(a: string, b: string): number {
  const [x, y] = [parts(a), parts(b)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
}

const worst = (list: Finding[]) => SEVERITY_ORDER.find((s) => list.some((f) => f.severity === s)) ?? "info";
const unique = (list: string[]) => [...new Set(list)];
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

function dependency(id: string, findings: Finding[]): Topic {
  const { name, version } = findings[0]!.pkg!;
  const flaws = unique(findings.map((f) => f.rule)).length;
  const severity = worst(findings);
  const dev = findings.every((f) => f.pkg!.dev);
  const exploited = findings.some((f) => f.exploited);
  const unfixed = unique(findings.filter((f) => !f.pkg!.fixed).map((f) => f.rule));
  const target = findings.flatMap((f) => f.pkg!.fixed ?? []).sort(compareVersions).at(-1);
  const files = unique(findings.flatMap((f) => f.pkg!.manifest ?? []));
  const major = target && parts(target)[0] !== parts(version)[0];
  const serious = severity === "critical" || severity === "high";
  const priority: Priority = exploited || (serious && !dev) ? "fix" : "check";
  return {
    id,
    priority,
    because: exploited
      ? `Its advisory points to CISA's list of flaws already used in real attacks.${dev ? " It is a development tool, so the danger is on the machine of whoever runs it." : ""}`
      : dev
        ? "It is a development tool: it does not go to production with the system."
        : serious
          ? "It is a dependency of the system, with a flaw rated high or critical."
          : "It is a dependency of the system, with a flaw of medium or low severity.",
    severity,
    title: target ? `Update ${name} from ${version} to ${target}` : `${name} ${version} has no fixed version yet`,
    what: `${name} ${version} has ${count(flaws, "published flaw")}. Having the package is not the same as being exposed: each flaw below says when it applies.`,
    fix: [
      target ? `Update ${name} to ${target} or newer${files.length ? ` (${files.join(", ")})` : ""}${flaws > 1 && !unfixed.length ? `: one update closes all ${flaws}` : ""}.` : "",
      unfixed.length ? `No fixed version is listed for ${unfixed.join(", ")}: avoid the affected feature or replace the package.` : "",
      major ? "It changes the major version, so something may stop working: read its migration notes and run the tests." : "",
    ].filter(Boolean).join(" "),
    confirm: "Does the project use the feature that each flaw describes? Even if not, updating is usually cheaper than proving it.",
    findings,
  };
}

function pattern(id: string, findings: Finding[]): Topic {
  const first = findings[0]!;
  const secret = isSecret(first);
  const known = secret ? SECRET : (GLOSSARY[first.rule] ?? GLOSSARY[cweOf(first)]);
  const real = findings.filter((f) => !inTest(f));
  const severity = worst(findings);
  const serious = severity === "critical" || severity === "high";
  const sure = real.some((f) => f.confidence === "high");
  const [priority, because]: [Priority, string] = !real.length
    ? ["last", `It is only in test files${secret ? ", where keys are usually invented" : ", which do not run in production"}.`]
    : secret
      ? ["fix", "A key outside the tests: if it is real, anyone with the code can use it."]
      : severity === "low" || severity === "info"
        ? ["last", "The tool itself rates it as low severity."]
        : serious && sure
          ? ["fix", "High severity, and the rule rarely raises a false alarm."]
          : ["check", real.every((f) => f.confidence === "low")
              ? "The rule declares low confidence: it recognizes the shape of the code, but does not know where the value comes from."
              : "The tool sees the pattern, not whether an attacker can reach it."];
  return {
    id,
    priority,
    because,
    severity,
    title: known?.title ?? first.title,
    what: known?.what ?? first.message ?? first.title,
    fix: known?.fix ?? "Follow the tool's own explanation and the links below.",
    confirm: known?.confirm ?? "Can someone outside control the value that gets to this line?",
    findings,
  };
}

const ORDER: Priority[] = ["fix", "check", "last"];

export function buildReport(dir: string, findings: Finding[]): Report {
  const groups = new Map<string, Finding[]>();
  for (const f of findings) {
    const id = f.pkg ? `deps:${f.pkg.name}@${f.pkg.version}` : isSecret(f) ? `secret:${inTest(f) ? "test" : "code"}` : `code:${f.rule}`;
    groups.set(id, [...(groups.get(id) ?? []), f]);
  }
  const topics = [...groups].map(([id, list]) => (list[0]!.pkg ? dependency(id, list) : pattern(id, list)));
  topics.sort(
    (a, b) => ORDER.indexOf(a.priority) - ORDER.indexOf(b.priority) || SEVERITY_ORDER.indexOf(a.severity) - SEVERITY_ORDER.indexOf(b.severity) || b.findings.length - a.findings.length || a.title.localeCompare(b.title),
  );
  const n = (p: Priority) => topics.filter((t) => t.priority === p).length;
  const summary = topics.length
    ? `${count(findings.length, "finding")} in ${count(topics.length, "subject")}: ${n("fix")} to fix first, ${n("check")} to confirm in the code, ${n("last")} to look at last.${n("fix") ? ` Start with: ${topics[0]!.title}.` : ""}`
    : "These checks found nothing. It does not mean that the system is safe: they do not test logic, permissions or the running system.";
  return { dir, summary, topics };
}

/** The part of an advisory that says who is affected; without such a section, its first paragraph. */
export function whenAffected(details: string): string {
  const lines = details.split(/\r?\n/);
  const heading = (l: string) => /^(#{1,6})\s+(.*)$/.exec(l);
  for (const wanted of [/affected|am i|conditions/i, /impact/i]) {
    const at = lines.findIndex((l) => wanted.test(heading(l)?.[2] ?? ""));
    if (at < 0) continue;
    const level = heading(lines[at]!)![1]!.length;
    const end = lines.findIndex((l, i) => i > at && (heading(l)?.[1]!.length ?? 9) <= level);
    const text = shorten(lines.slice(at + 1, end < 0 ? undefined : end).filter((l) => !heading(l)).join("\n"));
    if (text) return text;
  }
  return shorten(lines.filter((l) => !heading(l)).join("\n"));
}

/** Whole paragraphs up to about 600 characters. */
function shorten(text: string): string {
  let out = "";
  for (const p of text.trim().split(/\n\s*\n/)) {
    if (out && out.length + p.length > 600) break;
    out += `${out ? "\n\n" : ""}${p.trim()}`;
  }
  return out.length > 900 ? `${out.slice(0, 900).trimEnd()}…` : out;
}
