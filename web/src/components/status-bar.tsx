import { useEffect, useState } from "react";
import { EFFORTS } from "@/lib/commands";
import type { AppInfo, Limits, TabInfo } from "@/lib/engine";
import type { DoAsk } from "./chat/blocks";
import { Icon } from "./icons";
import { Level, PickMenu } from "./pick-menu";
import { Meter } from "./sidebar";
import { compact, elapsed, usd } from "@/lib/format";

const EFFORT: Record<string, { level: number; text: string; bars: string; detail: string }> = {
  low: { level: 1, text: "text-green", bars: "bg-green", detail: "thinks little: quick and spends less of the plan" },
  medium: { level: 2, text: "text-text", bars: "bg-text", detail: "balanced, for everyday work" },
  high: { level: 3, text: "text-yellow", bars: "bg-yellow", detail: "thinks more: for hard problems, slower" },
};

/** "12m", "3h", or the day of the week, as in the terminal. */
function until(epoch: number): string {
  const minutes = Math.ceil((epoch * 1000 - Date.now()) / 60_000);
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)}h`;
  return new Date(epoch * 1000).toLocaleDateString("en-US", { weekday: "short" }).toLowerCase();
}
function plan(limits: Limits | undefined) {
  return (["session", "week"] as const).flatMap((name) => {
    const used = limits?.[name];
    const resets = limits?.[name === "session" ? "sessionResets" : "weekResets"];
    if (used === undefined) return [];
    // Its window is over: phx has not heard the new number yet.
    const over = resets !== undefined && resets * 1000 < Date.now();
    return [{ name, used: over ? 0 : used, resets: resets && !over ? until(resets) : undefined }];
  });
}

/** How full the conversation is; a new one shows a dash instead of an empty bar. */
function Context({ used, size }: { used: number; size: number }) {
  if (!used) return <span className="text-dim">ctx —</span>;
  const part = size ? Math.min(1, used / size) : 0;
  return (
    <span className="flex shrink-0 items-center gap-2 text-dim" title={`${used.toLocaleString("en-US")} of ${size.toLocaleString("en-US")} tokens (${Math.round(part * 100)}%)`}>
      ctx
      <Meter value={part} label="context used" className="w-16" />
      <span>
        <span className="text-text">{compact(used)}</span>/{compact(size)}
      </span>
    </span>
  );
}

/** Tokens in and out, and how much of what went in came from the cache, which costs less. */
function Tokens({ tab }: { tab: TabInfo }) {
  const hit = tab.tokensIn ? tab.cacheRead / tab.tokensIn : 0;
  return (
    <span className={`hidden shrink-0 items-center gap-2 2xl:flex ${tab.tokensIn || tab.tokensOut ? "" : "text-dim"}`} title="Tokens in and out · from the cache">
      ↑{compact(tab.tokensIn)} ↓{compact(tab.tokensOut)}
      {tab.tokensIn > 0 && (
        <span className={`flex items-center gap-0.5 ${hit >= 0.5 ? "text-green" : hit > 0 ? "text-yellow" : "text-dim"}`}>
          <Icon name="cache" className="size-3.5" />
          {Math.round(hit * 100)}%
        </span>
      )}
    </span>
  );
}

/** "12s", "2m05": how long the answer has been running. */
function Elapsed({ since }: { since: number }) {
  const [now, setNow] = useState(since);
  useEffect(() => {
    const tick = () => setNow(Date.now());
    const first = setTimeout(tick);
    const every = setInterval(tick, 1000);
    return () => {
      clearTimeout(first);
      clearInterval(every);
    };
  }, [since]);
  return <span className="tabular-nums">{elapsed(now - since)}</span>;
}

/** Cents need more digits than dollars to move at all. */

/** What limits the model in use: a plan, the DeepSeek balance or the free requests of the day. */
function Usage({ app, cost }: { app: AppInfo; cost: number }) {
  if (app.deepseek) {
    const { balance, peak, until: end } = app.deepseek;
    const soon = Date.parse(end) - Date.now() < 20 * 3_600_000;
    const when = new Date(end).toLocaleString("en-US", { weekday: soon ? undefined : "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
    return (
      <>
        <span className="flex items-center gap-2">
          <Icon name="gauge" className="size-3.5" /> balance
          <span className={balance === undefined ? "" : balance < 0.5 ? "text-red" : balance < 1 ? "text-yellow" : "text-green"}>{balance === undefined ? "—" : `$${balance.toFixed(2)}`}</span>
        </span>
        <span className="hidden 2xl:inline">
          conversation <span className="text-text">{usd(cost)}</span>
        </span>
        <span className={peak ? "font-bold text-yellow" : "text-green"}>
          {peak ? "peak 2×" : "off-peak"} until {when}
        </span>
      </>
    );
  }
  if (app.free) {
    const { used, limit, warnAt } = app.free;
    return (
      <span className={`flex items-center gap-2 ${used >= limit ? "text-red" : used >= warnAt ? "text-yellow" : "text-green"}`}>
        <Icon name="gauge" className="size-3.5" /> free {used}/{limit}
      </span>
    );
  }
  const windows = plan(app.limits);
  if (!windows.length)
    return (
      <span className="flex items-center gap-2">
        <Icon name="gauge" className="size-3.5" /> plan —
      </span>
    );
  return windows.map((k) => {
    const tone = k.used >= 0.85 ? "red" : k.used >= 0.6 ? "yellow" : "green";
    return (
      <span key={k.name} className="flex items-center gap-2">
        {k.name}
        <Meter value={Math.min(1, k.used)} color={{ red: "bg-red", yellow: "bg-yellow", green: "bg-green" }[tone]} label={`${k.name} plan used`} className="w-16" />
        <span className={{ red: "text-red", yellow: "text-yellow", green: "text-green" }[tone]}>{Math.round(k.used * 100)}%</span>
        {k.resets && (
          <span className="hidden items-center gap-1 2xl:flex" title={`resets: ${k.resets}`}>
            <Icon name="reset" className="size-3.5" />
            {k.resets}
          </span>
        )}
      </span>
    );
  });
}

const SYNC = { idle: { color: "text-dim", label: "Synced: click to sync now" }, running: { color: "text-accent", label: "Syncing…" }, error: { color: "text-red", label: "Sync failed: click to try again" } };

export function StatusBar({ app, tab, ask, onPalette, onHistory, onUsage }: { app?: AppInfo; tab?: TabInfo; ask: DoAsk; onPalette: () => void; onHistory: () => void; onUsage: () => void }) {
  return (
    <footer className="flex h-9 shrink-0 items-center gap-3 overflow-x-auto min-[1800px]:gap-4 bg-raised px-3 text-xs whitespace-nowrap">
      {app && tab && (
        <>
          <div className={`flex h-6 items-center rounded-full font-bold ${app.agent.id ? "bg-purple text-bg" : "bg-line text-text"}`}>
            <button onClick={() => ask({ do: "action", id: "mode" })} title="Shift Tab" className={`flex h-full min-w-16 items-center justify-center gap-1.5 rounded-full px-2.5 text-bg ${tab.mode === "agent" ? "bg-accent" : "bg-blue"}`}>
              {tab.busy && <Icon name="loading" className="size-3.5 animate-spin motion-reduce:animate-none" />}
              {tab.mode.toUpperCase()}
              {tab.busy && tab.since && <Elapsed since={tab.since} />}
            </button>
            <button onClick={() => ask({ do: "action", id: "agents" })} aria-label={`Agent: ${app.agent.name}`} aria-haspopup="dialog" title="Agents" className="flex h-full items-center gap-1.5 rounded-r-full pr-2 pl-2">
              <Icon name="agent" />
              {app.agent.name}
              <Icon name="chevron" />
            </button>
          </div>
          <div className="-mx-2 flex items-center gap-1">
            <PickMenu
              label="Model"
              value={tab.model}
              width="w-[25rem]"
              choices={[
                ...app.models.map((m) => ({ value: m.id, label: m.label, detail: m.detail, group: m.group, warning: m.unavailable && (m.unavailable.startsWith("no key") ? "needs a key" : m.unavailable) })),
                // One typed by name (/model claude-…).
                ...(app.models.some((m) => m.id === tab.model) ? [] : [{ value: tab.model, label: tab.modelLabel, group: "Other" }]),
              ]}
              onChoose={(v) => ask({ do: "model", index: app.models.findIndex((m) => m.id === v) })}
            >
              <span className="font-bold text-white">{tab.modelLabel}</span>
              {app.economy && <span className="text-green">economy</span>}
            </PickMenu>
            <PickMenu
              label="Effort"
              value={app.effort}
              choices={EFFORTS.map((e) => ({ value: e, label: e, detail: EFFORT[e]!.detail, mark: <Level of={EFFORT[e]!.level} color={EFFORT[e]!.bars} /> }))}
              onChoose={(level) => ask({ do: "effort", level })}
            >
              <Level of={EFFORT[app.effort]?.level ?? 0} color={EFFORT[app.effort]?.bars ?? ""} />
              <span className={EFFORT[app.effort]?.text}>{app.effort}</span>
            </PickMenu>
          </div>
          <Context used={tab.contextUsed} size={tab.contextWindow} />
          <Tokens tab={tab} />
          <button onClick={() => ask({ do: "action", id: "usage" })} title="Plan usage" className="hidden items-center gap-4 text-dim hover:text-text xl:flex">
            <Usage app={app} cost={tab.costUsd ?? 0} />
          </button>
          {!app.redact && (
            <span className="text-red" title="/filter turns it on">
              filter off
            </span>
          )}
        </>
      )}
      <div className="ml-auto flex shrink-0 items-center gap-3 text-dim">
        {tab?.branch && (
          <span className="hidden items-center gap-1 text-purple min-[1360px]:flex" title={`Branch: ${tab.branch}`}>
            <Icon name="branch" className="size-3.5" />
            <span className="max-w-24 truncate min-[1800px]:max-w-40">{tab.branch}</span>
          </span>
        )}
        {app && app.sync !== "off" && (
          <button onClick={() => ask({ do: "action", id: "sync" })} aria-label={SYNC[app.sync].label} title={SYNC[app.sync].label} className={`hidden items-center gap-1 hover:text-text sm:flex ${SYNC[app.sync].color}`}>
            <Icon name="sync" className={`size-3.5 ${app.sync === "running" ? "animate-spin motion-reduce:animate-none" : ""}`} />
            {app.sync === "error" && "offline"}
          </button>
        )}
        {(
          [
            ["^d", "usage", onUsage, "hidden lg:block"],
            ["^h", "history", onHistory, "hidden lg:block"],
            ["^k", "commands", onPalette, "hidden sm:block"],
          ] as const
        ).map(([key, name, open, shown]) => (
          <button key={key} onClick={open} aria-label={name} title={name} className={`hover:text-text ${shown}`}>
            <kbd className="font-bold text-text">{key}</kbd>
            <span className="hidden min-[1800px]:inline"> {name}</span>
          </button>
        ))}
      </div>
    </footer>
  );
}
