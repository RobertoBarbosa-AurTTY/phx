/** The documentation may only name files and commands that exist: an AI that maintains phx trusts it. */
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { basename, join } from "node:path";

const ROOT = join(import.meta.dir, "..");
const DOCS = ["README.md", "AGENTS.md", "CLAUDE.md", "docs/ARCHITECTURE.md", "docs/WEB.md", "docs/PRD.md", "docs/DECISIONS.md", "docs/LEARNING.md", "web/README.md", "web/CLAUDE.md", "knowledge/README.md"];
const read = (f: string) => readFileSync(join(ROOT, f), "utf8");
const files = [...new Bun.Glob("**/*.{ts,tsx,mts,cjs,mjs,js,py,sh,lua,md,json,toml}").scanSync({ cwd: ROOT, dot: false })].filter((f) => !/(^|\/)(node_modules|out)\/|^web\/studio\//.test(f));
/** Written by phx in a user's project or folder, not part of the repository. */
const OF_THE_USER = new Set(["PRD.md", "architecture.json", "architecture.generated.md", "screens.json", "telas.json", "delivery.md", "agenda.md", "estado.md", "config.json", "web.json", "sync.json", "CLAUDE.md"]);

/** `a/{b,c}.ts` → a/b.ts, a/c.ts */
const expand = (s: string): string[] => {
  const m = s.match(/^(.*)\{([^}]+)\}(.*)$/);
  return m ? m[2]!.split(",").flatMap((x) => expand(m[1]! + x.trim() + m[3]!)) : [s];
};

for (const doc of DOCS) {
  test(`${doc} names only files that exist`, () => {
    const named = [...read(doc).matchAll(/`([^`\s]+\.(?:tsx?|cjs|mjs|py|sh|lua|md|json|toml))(?::\d+)?`/g)].flatMap((m) => expand(m[1]!));
    const missing = named.filter((n) => {
      if (/^[~/$<.]|[*<>]|:\/\/|node_modules/.test(n) || OF_THE_USER.has(basename(n))) return false;
      return !files.some((f) => f === n || f.endsWith(`/${n}`));
    });
    expect([...new Set(missing)]).toEqual([]);
  });

  test(`${doc} names only commands that exist`, () => {
    const scripts = new Set(["package.json", "web/package.json"].flatMap((f) => Object.keys(JSON.parse(read(f)).scripts)));
    const named = [...read(doc).matchAll(/\bbun run ([\w:-]+)(?![\w./-])/g)].map((m) => m[1]!);
    expect(named.filter((n) => !scripts.has(n))).toEqual([]);
  });
}
