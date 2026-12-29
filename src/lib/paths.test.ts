import { afterAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { ownDir } from "./paths.js";

const root = mkdtempSync(join(tmpdir(), "phx-own-"));
afterAll(() => rmSync(root, { recursive: true, force: true }));

const file = (path: string, text: string) => {
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
};

describe("ownDir", () => {
  test("copies the folder from the vault that has it, once, and leaves the vault alone", () => {
    const home = join(root, "home");
    const target = join(root, "data/study");
    const source = join(home, "Documents/Obsidian Vault/Estudos/Phoenix A");
    mkdirSync(join(home, "Obsidian Vault"), { recursive: true });
    file(join(source, "aulas/01.md"), "from the vault");
    file(join(source, "erros.md"), "old");
    file(join(target, "erros.md"), "already here");

    expect(ownDir("study", ["Estudos", "Phoenix A"], home, target, join(root, "data/.imported-study"))).toBe(target);
    expect(readFileSync(join(target, "aulas/01.md"), "utf8")).toBe("from the vault");
    expect(readFileSync(join(target, "erros.md"), "utf8")).toBe("already here");
    expect(readFileSync(join(source, "erros.md"), "utf8")).toBe("old");

    // A file removed here stays removed: the copy does not run again.
    rmSync(join(target, "aulas/01.md"));
    ownDir("study", ["Estudos", "Phoenix A"], home, target, join(root, "data/.imported-study"));
    expect(existsSync(join(target, "aulas/01.md"))).toBe(false);
  });

  test("without a vault nothing is created", () => {
    const target = join(root, "none/tickets");
    ownDir("tickets", ["Claude", "Tickets"], join(root, "nobody"), target, join(root, "none/.imported-tickets"));
    expect(existsSync(join(root, "none"))).toBe(false);
  });
});
