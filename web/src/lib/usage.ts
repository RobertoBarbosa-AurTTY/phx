/** Today's usage, as phx computes it (phoenix-a/src/lib/dashboard.ts and delegations.ts). */
export interface UsageLine {
  label: string;
  calls: number;
  tokens: number;
  /** USD really paid; null = covered by the plan. */
  paid: number | null;
  /** The same tokens at the Claude API price. */
  claudeEquiv: number;
  quota?: { used: number; limit: number };
}

export interface Delegations {
  total: number;
  patches: number;
  testPassed: number;
  applied: number;
  appliedWithProof: number;
  discarded: number;
  pending: number;
  empty: number;
  failed: number;
  cost: number;
  costPerApplied: number | null;
  hitRate: number | null;
}

export interface Usage {
  /** yyyy-mm-dd, local time. */
  day: string;
  lines: UsageLine[];
  paidUsd: number;
  savedUsd: number;
  freeReset: string;
  delegations: { today: Delegations; last30Days: Delegations };
}
