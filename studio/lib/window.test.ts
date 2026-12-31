import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { PROVIDERS } from "./ai";

const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

describe("the studio inside the phx window", () => {
  it("may reach every AI provider it offers", () => {
    const conf = JSON.parse(read("../../apps/desktop/tauri.conf.json")) as { app: { security: { csp: Record<string, string> } } };
    const allowed = conf.app.security.csp["connect-src"]?.split(" ") ?? [];
    for (const { baseUrl } of PROVIDERS) expect(allowed).toContain(new URL(baseUrl).origin);
  });

  /** With the hand nothing can be selected: opening with it looks like a frozen screen. */
  it("does not open with the hand tool of the last visit", () => {
    expect(read("../app/Editor.tsx")).not.toContain("setMode(ui.mode)");
  });
});
