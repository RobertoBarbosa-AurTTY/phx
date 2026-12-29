/** How numbers, money and dates are written, the same in every panel. phx-web has its own copy (web/src/lib/format.ts). */

/** 950, 9.4k, 31k, 1.0M */
export function compact(n: number): string {
  if (n < 1000) return String(n);
  if (n < 9950) return `${(n / 1000).toFixed(1)}k`;
  if (n < 999_500) return `${Math.round(n / 1000)}k`;
  return `${(n / 1_000_000).toFixed(1)}M`;
}

/** An amount in a report: $0, $0.0042, $0.12, $3.50 */
export const money = (v: number) => (v === 0 ? "$0" : `$${v.toFixed(v < 0.01 ? 4 : 2)}`);

/** An amount that grows while you look: cents need more digits than dollars to move at all. */
export const usd = (v: number) => (v === 0 ? "$0" : `$${v.toFixed(v < 0.01 ? 4 : v < 1 ? 3 : 2)}`);

export const pad2 = (n: number) => String(n).padStart(2, "0");

/** 2026-12-27, in local time */
export const localDay = (d: Date) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
/** 27/12 */
export const dayMonth = (d: Date) => `${pad2(d.getDate())}/${pad2(d.getMonth() + 1)}`;
/** 14:05 */
export const clock = (d: Date) => `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;

/** "12s", "2m05": how long something has been running. */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m${String(s % 60).padStart(2, "0")}`;
}
