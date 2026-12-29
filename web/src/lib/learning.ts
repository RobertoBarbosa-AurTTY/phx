/** How well a stretch of a book does in the tests of phx's search, as phx computes it (phoenix-a/src/lib/learning.ts). */
export type Level = "good" | "mid" | "bad" | "none";

export const LEVEL_LABEL: Record<Level, string> = { good: "80% ou mais", mid: "50 a 79%", bad: "abaixo de 50%", none: "nunca testado" };
export const LEVEL_COLOR: Record<Level, string> = { good: "var(--color-green)", mid: "var(--color-yellow)", bad: "var(--color-red)", none: "#5b6273" };
export const levelOf = (rate?: number): Level => (rate === undefined ? "none" : rate >= 0.8 ? "good" : rate >= 0.5 ? "mid" : "bad");

export const pct = (v: number) => `${Math.round(v * 100)}%`;
