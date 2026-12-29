import { describe, expect, test } from "bun:test";
import { themeByName } from "../../theme.js";
import { historyRows } from "./history.js";

const h: any = { day: "2026-12-19", lines: [], summary: [] };
const tk = (id: number, status: string, title: string, at: string) => ({ id, uid: "u", title, status, project: "p", created: "", updated: at, delivered: at, minutes: 30, scope: "", result: "", path: "" });
const ctx: any = { t: themeByName("onyx"), chatOuterW: 100, chatH: 30, project: "p", historyTickets: [tk(1, "done", "Old one", "2026-12-10T10:00"), tk(2, "cancelled", "New one", "2026-12-18T10:00")] };
const text = (rows: ReturnType<typeof historyRows>) => rows.map((r) => r.segs.map((s) => s.text).join(""));

describe("history panel tabs", () => {
  test("both tabs are clickable, with their counts", () => {
    const rows = historyRows(h, 0, ctx);
    expect(rows.some((r) => r.segs.some((s) => s.action === "histtab:tickets"))).toBe(true);
    expect(text(rows).some((l) => /tickets\s+2/.test(l))).toBe(true);
  });

  test("tickets tab: newest first, each row opens its ticket, summary at the end", () => {
    const rows = historyRows(h, 0, ctx, "tickets");
    const lines = text(rows);
    expect(lines.findIndex((l) => l.includes("New one"))).toBeLessThan(lines.findIndex((l) => l.includes("Old one")));
    expect(rows.some((r) => r.action === "ticketopen:2")).toBe(true);
    expect(lines.some((l) => l.includes("1 done") && l.includes("1 cancelled"))).toBe(true);
  });
});
