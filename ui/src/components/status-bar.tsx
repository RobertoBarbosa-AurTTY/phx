import { useEffect, useId, useRef, useState } from "react";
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

const TONE = { red: { text: "text-red", bar: "bg-red" }, yellow: { text: "text-yellow", bar: "bg-yellow" }, green: { text: "text-green", bar: "bg-green" } };
const tone = (used: number) => (used >= 0.85 ? "red" : used >= 0.6 ? "yellow" : "green");
const percent = (part: number) => `${Math.round(part * 100)}%`;
const money = (balance: number | undefined) => (balance === undefined ? "—" : `$${balance.toFixed(2)}`);
const balanceText = (balance: number | undefined) => (balance === undefined ? "" : balance < 0.5 ? "text-red" : balance < 1 ? "text-yellow" : "text-green");

/** A small donut of how much of a plan window is used. */
function Ring({ value }: { value: number }) {
  return (
    <span
      aria-hidden
      className="size-4 shrink-0 rounded-full"
      style={{ background: `conic-gradient(var(--color-${tone(value)}) ${Math.min(1, value) * 100}%, var(--color-line) 0)`, mask: "radial-gradient(farthest-side, transparent 55%, #000 58%)" }}
    />
  );
}

/** One line of the panel: a name, a bar, its number and a note. */
function Row({ name, value, color, text, note }: { name: string; value: number; color: keyof typeof TONE; text: string; note?: string }) {
  return (
    <>
      <span className="text-dim">{name}</span>
      <Meter value={Math.min(1, value)} color={TONE[color].bar} label={`${name} used`} className="w-full" />
      <span className={value ? TONE[color].text : "text-dim"}>{text}</span>
      <span className="text-right text-dim">{note}</span>
    </>
  );
}

/** What limits the model in use: a plan, the DeepSeek balance or the free requests of the day. */
function Usage({ app, cost }: { app: AppInfo; cost: number }) {
  if (app.deepseek) {
    const { balance, peak, until: end } = app.deepseek;
    const soon = Date.parse(end) - Date.now() < 20 * 3_600_000;
    const when = new Date(end).toLocaleString("en-US", { weekday: soon ? undefined : "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
    return (
      <>
        <span className="text-dim">balance</span>
        <span className={`col-span-3 ${balanceText(balance)}`}>{money(balance)}</span>
        <span className="text-dim">conversation</span>
        <span className="col-span-3">{usd(cost)}</span>
        <span className="text-dim">price</span>
        <span className={`col-span-3 ${peak ? "font-bold text-yellow" : "text-green"}`}>
          {peak ? "peak 2×" : "off-peak"} until {when}
        </span>
      </>
    );
  }
  if (app.free) {
    const { used, limit, warnAt } = app.free;
    return <Row name="free" value={limit ? used / limit : 0} color={used >= limit ? "red" : used >= warnAt ? "yellow" : "green"} text={`${used}/${limit}`} />;
  }
  const windows = plan(app.limits);
  if (!windows.length)
    return (
      <>
        <span className="text-dim">plan</span>
        <span className="col-span-3 text-dim">—</span>
      </>
    );
  return windows.map((k) => <Row key={k.name} name={k.name} value={k.used} color={tone(k.used)} text={percent(k.used)} note={k.resets && `resets ${/^\d/.test(k.resets) ? "in " : ""}${k.resets}`} />);
}

/** The plan in short, in the status bar; a click opens the numbers, the context and the tokens. */
function PlanButton({ app, tab, ask }: { app: AppInfo; tab: TabInfo; ask: DoAsk }) {
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const context = tab.contextWindow ? Math.min(1, tab.contextUsed / tab.contextWindow) : 0;
  // A filling conversation shows on the bar itself, without a click.
  const full = context >= 0.6;
  const hit = tab.tokensIn ? tab.cacheRead / tab.tokensIn : 0;
  const { deepseek, free } = app;
  const windows = deepseek || free ? [] : plan(app.limits);
  const said = [
    ...(deepseek ? [`balance ${money(deepseek.balance)}`, ...(deepseek.peak ? ["peak 2×"] : [])] : []),
    ...(free ? [`free ${free.used}/${free.limit}`] : []),
    ...windows.map((k) => `${k.name} ${percent(k.used)}`),
    ...(full ? [`context ${percent(context)}`] : []),
  ].join(", ");

  return (
    <>
      <button
        ref={button}
        popoverTarget={id}
        aria-label={said ? `Plan and context: ${said}` : "Plan and context"}
        aria-haspopup="dialog"
        aria-expanded={open}
        title={said || "Plan and context"}
        className="flex h-6 shrink-0 items-center gap-2 rounded-md border border-line px-2 text-dim transition-colors hover:bg-selected aria-expanded:bg-selected"
      >
        {deepseek ? (
          <>
            <Icon name="gauge" className="size-3.5" />
            <span className={balanceText(deepseek.balance)}>{money(deepseek.balance)}</span>
            {deepseek.peak && <span className="font-bold text-yellow">peak 2×</span>}
          </>
        ) : free ? (
          <span className={`flex items-center gap-2 ${free.used >= free.limit ? "text-red" : free.used >= free.warnAt ? "text-yellow" : "text-green"}`}>
            <Icon name="gauge" className="size-3.5" /> free {free.used}/{free.limit}
          </span>
        ) : windows.length ? (
          windows.map((k) => (
            <span key={k.name} className="flex items-center gap-1.5">
              <Ring value={k.used} />
              <span className={TONE[tone(k.used)].text}>{percent(k.used)}</span>
            </span>
          ))
        ) : (
          <>
            <Icon name="gauge" className="size-3.5" /> plan —
          </>
        )}
        {full && <span className={TONE[tone(context)].text}>ctx {percent(context)}</span>}
        <Icon name="chevron" className={`size-3.5 transition-transform duration-150 ${open ? "rotate-180" : ""}`} />
      </button>
      <div
        ref={panel}
        id={id}
        popover="auto"
        role="dialog"
        tabIndex={-1}
        aria-label="Plan and context"
        // Esc closes only this: the page would also stop the answer being written.
        onKeyDown={(e) => e.key === "Escape" && e.stopPropagation()}
        onBeforeToggle={(e) => {
          if (e.newState !== "open") return;
          e.currentTarget.setAttribute("autofocus", "");
          // The bar scrolls sideways on a phone, so the panel is placed by hand, inside the window.
          const box = button.current!.getBoundingClientRect();
          e.currentTarget.style.bottom = `${innerHeight - box.top + 10}px`;
          e.currentTarget.style.left = `${Math.max(8, box.left)}px`;
        }}
        onToggle={(e) => {
          const opened = e.newState === "open";
          setOpen(opened);
          if (!opened) return;
          const el = e.currentTarget;
          el.style.left = `${Math.max(8, Math.min(parseFloat(el.style.left), innerWidth - el.offsetWidth - 8))}px`;
        }}
        className="fixed inset-auto m-0 w-96 max-w-[calc(100vw-1rem)] rounded-xl border border-line bg-panel p-3 text-xs text-text shadow-2xl shadow-black/70 outline-none"
      >
        <div className="grid grid-cols-[auto_1fr_auto_auto] items-center gap-x-3 gap-y-2.5">
          <Usage app={app} cost={tab.costUsd ?? 0} />
          <Row name="context" value={context} color={tone(context)} text={tab.contextUsed ? percent(context) : "—"} note={tab.contextUsed ? `${compact(tab.contextUsed)}/${compact(tab.contextWindow)}` : undefined} />
          <span className="text-dim">tokens</span>
          <span className="col-span-3 flex items-center gap-3" title="Tokens in and out · from the cache">
            ↑{compact(tab.tokensIn)} ↓{compact(tab.tokensOut)}
            {tab.tokensIn > 0 && (
              <span className={`flex items-center gap-0.5 ${hit >= 0.5 ? "text-green" : hit > 0 ? "text-yellow" : "text-dim"}`}>
                <Icon name="cache" className="size-3.5" />
                {percent(hit)}
              </span>
            )}
          </span>
        </div>
        <button
          onClick={() => {
            panel.current?.hidePopover();
            ask({ do: "action", id: "usage" });
          }}
          className="mt-3 w-full border-t border-line pt-2 text-left text-dim hover:text-text"
        >
          All usage
        </button>
      </div>
    </>
  );
}

export function StatusBar({ app, tab, ask, updating, onUpdate, onHistory, onUsage }: { app?: AppInfo; tab?: TabInfo; ask: DoAsk; updating: boolean; onUpdate: () => void; onHistory: () => void; onUsage: () => void }) {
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
          <PlanButton app={app} tab={tab} ask={ask} />
          {!app.redact && (
            <button onClick={() => ask({ do: "submit", tab: tab.id, text: "/filter on" })} title="Turn the filter on" className="flex h-6 shrink-0 items-center gap-1.5 rounded-md border border-red/40 px-2 text-red transition-colors hover:bg-selected">
              <Icon name="shieldOff" className="size-3.5" />
              filter off
            </button>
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
        {app && (
          <button
            onClick={onUpdate}
            disabled={updating}
            aria-label={updating ? "Updating phx" : app.update ? `Update phx to ${app.update}` : "Check for updates"}
            title={app.update ? `phx ${app.update} is out (this is ${app.version}): click to install it and start again` : `phx ${app.version}: click to check for updates`}
            className={app.update ? "flex h-6 items-center gap-1.5 rounded-md bg-accent px-2 font-bold text-bg" : "hidden items-center hover:text-text sm:flex"}
          >
            <Icon name="update" className={`size-3.5 ${updating ? "animate-spin motion-reduce:animate-none" : ""}`} />
            {app.update && (updating ? "Updating…" : `Update ${app.update}`)}
          </button>
        )}
        {(
          [
            ["gauge", "^d", "usage", onUsage],
            ["clock", "^h", "history", onHistory],
          ] as const
        ).map(([icon, key, name, open]) => (
          <button key={key} onClick={open} aria-label={name} title={`${name} (${key})`} className="hidden hover:text-text sm:block">
            <Icon name={icon} />
          </button>
        ))}
      </div>
    </footer>
  );
}
