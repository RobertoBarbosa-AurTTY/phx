import type { Kind } from "./tokens";

/** The parts added in phx. Their content is typed as "a|b|c" in the text fields, rows of a table by ";". */
export const EXTRA_KINDS = ["chart", "table", "kpi", "timeline", "scanner", "avatar", "badge", "rating", "stepper", "accordion", "drawer"] as const;
export type ExtraKind = (typeof EXTRA_KINDS)[number];
export const isExtra = (k: Kind): k is ExtraKind => (EXTRA_KINDS as readonly string[]).includes(k);

export const list = (s: string | undefined, by = "|") => (s ?? "").split(by).map((x) => x.trim()).filter(Boolean);
