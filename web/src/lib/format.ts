/** How phx-web writes numbers, money and time: the same as the terminal (phoenix-a/src/lib/format.ts), which the page cannot import. */

/** 950, 9.4k, 31k, 1.0M */
export function compact(n: number): string {
  if (n < 1000) return String(n);
  if (n < 9950) return `${(n / 1000).toFixed(1)}k`;
  if (n < 999_500) return `${Math.round(n / 1000)}k`;
  return `${(n / 1_000_000).toFixed(1)}M`;
}

/** An amount in a report; what was saved may be negative. */
export const money = (v: number) => `${v < 0 ? "-" : ""}$${v === 0 ? "0" : Math.abs(v).toFixed(Math.abs(v) < 0.01 ? 4 : 2)}`;

/** An amount that grows while you look: cents need more digits than dollars to move at all. */
export const usd = (v: number) => (v === 0 ? "$0" : `$${v.toFixed(v < 0.01 ? 4 : v < 1 ? 3 : 2)}`);

/** Lowercase and without accents, to compare what someone typed. */
export const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** "12s", "2m05": how long something has been running. */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m${String(s % 60).padStart(2, "0")}`;
}
