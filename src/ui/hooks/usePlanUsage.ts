/**
 * Keeps the plan gauge in the status bar current without a click: Claude Code's /usage report
 * is fetched when Phoenix A starts and every few minutes after (lib/usageReport.ts: a local
 * command, no model turn, no cost). Answers also refresh it through rate_limit_event.
 */
import { useEffect } from "react";
import { applyUsageReport, limitsFromUsageReport } from "../../claude/streamJson.js";
import { fetchUsageReport } from "../../lib/usageReport.js";
import type { AppCore } from "./useAppCore.js";

export const PLAN_REFRESH_MS = 5 * 60_000;

export function usePlanUsage(core: AppCore) {
  const { dispatch, stateRef } = core;
  useEffect(() => {
    let alive = true;
    let running = false;
    const refresh = () => {
      if (running) return;
      running = true;
      fetchUsageReport()
        .then((text) => {
          const r = limitsFromUsageReport(text);
          if (alive && r) dispatch({ type: "set-limits", limits: applyUsageReport(stateRef.current.limits, r) });
        })
        // No claude, not logged in, offline: the gauge keeps what it had; a click still shows the error.
        .catch(() => {})
        .finally(() => (running = false));
    };
    refresh();
    const timer = setInterval(refresh, PLAN_REFRESH_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, []);
}
