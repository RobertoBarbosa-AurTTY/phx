import { describe, expect, it } from "bun:test";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import type { MemoryMapData } from "./graph";

/** readMemory in a process of its own, with `home` as the home folder: it looks there when it is loaded. */
function readIn(home: string): MemoryMapData {
  const code = `const { readMemory } = await import("./src/lib/read-memory.ts"); process.stdout.write(JSON.stringify(await readMemory()));`;
  const env = { PATH: process.env.PATH ?? "", HOME: home };
  const run = Bun.spawnSync([process.execPath, "--conditions=react-server", "-e", code], { cwd: join(import.meta.dir, "../.."), env });
  if (!run.success) throw new Error(run.stderr.toString());
  return JSON.parse(run.stdout.toString()) as MemoryMapData;
}

function inHome(files: Record<string, string>, check: (map: MemoryMapData) => void) {
  const home = mkdtempSync(join(tmpdir(), "phx-memory-map-"));
  try {
    for (const [name, text] of Object.entries(files)) {
      mkdirSync(dirname(join(home, name)), { recursive: true });
      writeFileSync(join(home, name), text);
    }
    check(readIn(home));
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

const PHX = ".local/share/phoenix-a/memory/-work-shop";
const note = (day: number, title: string) =>
  `---\nprojeto: /work/shop\n---\n\n# ${title}\n\n## 2026-12-${String(day).padStart(2, "0")} 09:10 · sonnet\n\n**Pedido:** ${title}\n\n**Resposta:** done\n`;
const roots = (map: MemoryMapData) => map.nodes.filter((n) => !n.depth).map((n) => n.title);
const notes = (map: MemoryMapData) => map.nodes.filter((n) => n.depth === 1);

describe("readMemory", () => {
  it("joins what Claude and phx keep about the same project", () => {
    inHome(
      {
        ".claude/projects/-work-shop/memory/style.md": "---\nname: style\ntype: feedback\n---\nAnswer in short sentences.\n",
        [`${PHX}/estado.md`]: "# Onde paramos (2026-12-29 09:12)\n\n## Objetivo\n\nSell coffee online.\n\n## Pendente\n\nThe checkout page.\n",
        [`${PHX}/sessoes/2026-12-29T0910_a.md`]: note(29, "create the checkout page"),
      },
      (map) => {
        expect(roots(map)).toEqual(["shop"]);
        expect(notes(map).map((n) => [n.type, n.title])).toEqual([
          ["feedback", "style"],
          ["estado", "onde paramos"],
          ["conversa", "29/12 · create the checkout page"],
        ]);
        const state = map.nodes.indexOf(notes(map)[1]!);
        expect(notes(map)[1]!.text).toBe("Sell coffee online.");
        expect(map.tree.filter(([p]) => p === state).map(([, c]) => map.nodes[c]!.title)).toEqual(["Objetivo", "Pendente"]);
      },
    );
  });

  it("shows a project only phx knows, with its latest 20 conversations", () => {
    const files = Object.fromEntries(Array.from({ length: 22 }, (_, i) => [`${PHX}/sessoes/2026-12-${String(i + 1).padStart(2, "0")}T0900_${i}.md`, note(i + 1, `request ${i + 1}`)]));
    inHome(files, (map) => {
      expect(map.nodes.filter((n) => !n.depth).map((n) => n.path)).toEqual(["/work/shop"]);
      expect(notes(map)).toHaveLength(20);
      expect(notes(map)[0]!.title).toBe("03/12 · request 3");
    });
  });

  it("is empty with no memory at all", () => {
    inHome({}, (map) => expect(map.nodes).toEqual([]));
  });
});
