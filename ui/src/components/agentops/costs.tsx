import { type ReactNode, useMemo, useState } from "react";
import { costsOf, type Member, type Run } from "@/lib/agentops";
import { compact, elapsed, money } from "@/lib/format";

const unknown = <span className="text-dim">not reported</span>;
/** What a use costs, or why it has no price. */
const price = (provider: string, usd: number | undefined) => (usd === undefined ? (provider === "claude" ? "plan" : unknown) : usd ? `≈ ${money(usd)}` : "free");

function Table({ heads, children }: { /** The first two are text, the others numbers. */ heads: string[]; children: ReactNode }) {
  return (
    <table className="mt-2 w-full table-fixed text-left [&_td]:truncate [&_td]:px-2.5 [&_td]:py-1.5 [&_td:nth-child(n+3)]:text-right [&_td:nth-child(n+3)]:tabular-nums">
      <thead className="text-xs text-dim">
        <tr className="border-b border-line [&>th]:px-2.5 [&>th]:pb-1.5 [&>th]:font-normal [&>th:nth-child(n+3)]:text-right">
          {heads.map((h) => (
            <th key={h}>{h}</th>
          ))}
        </tr>
      </thead>
      <tbody className="[&>tr]:border-b [&>tr]:border-line/50">{children}</tbody>
    </table>
  );
}

/** What was used: exact by model, and as Claude Code counts it by agent. */
export function Costs({ runs, run, members }: { runs: Run[]; run?: Run; members: Member[] }) {
  const [every, setEvery] = useState(false);
  const scope = useMemo(() => (every ? runs : run ? [run] : []), [every, runs, run]);
  const costs = useMemo(() => costsOf(scope), [scope]);
  const sum = (of: "input" | "output" | "cached") => (costs.models.length ? compact(costs.models.reduce((n, m) => n + m[of], 0)) : "–");
  const add = (of: "failed" | "retries") => costs.agents.reduce((n, a) => n + a[of], 0);
  const bars = costs.agents.flatMap((a) => (a.tokens ? [{ ...a, tokens: a.tokens }] : []));
  const most = Math.max(...bars.map((b) => b.tokens));
  const nameOf = (a: { name: string; key: string }) => (a.key.startsWith("true") ? "Orchestrator" : (members.find((m) => m.id === a.name)?.name ?? a.name));
  const plan = costs.models.some((m) => m.provider === "claude");
  const tiles = [
    [sum("input"), "tokens in"],
    [sum("cached"), "from the cache"],
    [sum("output"), "tokens out"],
    [costs.usd === undefined ? (plan ? "plan" : "–") : `≈ ${money(costs.usd)}`, costs.usd !== undefined && plan ? "cost, besides the plan" : "cost"],
    [add("failed"), "failed"],
    [add("retries"), "retries"],
  ] as const;
  return (
    <div className="min-w-0 flex-1 overflow-y-auto p-5 text-[13px]">
      <div className="mb-3 flex items-center gap-4 text-xs text-dim">
        <label className="flex cursor-pointer items-center gap-1.5">
          <input type="checkbox" checked={every} onChange={(e) => setEvery(e.target.checked)} className="accent-accent" />
          every request
        </label>
        {costs.untold > 0 && <span>{scope.length === 1 ? "This request did not say what it used, or did not end yet." : `${costs.untold} of ${scope.length} requests did not say what they used: they are not in the sums.`}</span>}
      </div>
      <dl className="mb-5 grid grid-cols-[repeat(auto-fit,minmax(8.5rem,1fr))] gap-2.5">
        {tiles.map(([n, label]) => (
          <div key={label} className="flex flex-col-reverse rounded-box border border-line bg-panel px-3 py-2">
            <dt className="text-xs text-dim">{label}</dt>
            <dd className="text-[22px] leading-tight font-bold text-white">{n}</dd>
          </div>
        ))}
      </dl>
      <h2 className="font-bold text-white">By model</h2>
      <Table heads={["model", "provider", "requests", "tokens in", "from the cache", "tokens out", "cost"]}>
        {costs.models.map((m) => (
          <tr key={`${m.provider} ${m.model}`}>
            <td className="text-white">{m.model}</td>
            <td>{m.provider}</td>
            <td>{m.requests}</td>
            <td>{compact(m.input)}</td>
            <td>{compact(m.cached)}</td>
            <td>{compact(m.output)}</td>
            <td>{price(m.provider, m.usd)}</td>
          </tr>
        ))}
      </Table>
      {!costs.models.length && <p className="p-3 text-dim">Nothing yet. Each answer adds what it used, when it ends.</p>}
      {costs.handed > 0 && <p className="mt-2 border-l-2 border-yellow pl-2.5">Work handed to another program is not in these sums. What it cost is in the usage panel of the chat.</p>}
      {bars.length > 0 && (
        <>
          <h2 className="mt-6 font-bold text-white">Tokens by agent</h2>
          <ul className="mt-2 space-y-1.5">
            {bars.map((b) => (
              <li key={b.key} title={`${nameOf(b)}: ${b.tokens} tokens`} className="grid grid-cols-[10rem_1fr] items-center gap-3">
                <span className="truncate">{nameOf(b)}</span>
                <span className="flex items-center gap-2.5">
                  <span className="h-3.5 rounded-r bg-blue" style={{ width: `calc((100% - 4rem) * ${b.tokens / most})` }} />
                  <span className="text-dim tabular-nums">{compact(b.tokens)}</span>
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      <h2 className="mt-6 font-bold text-white">By agent</h2>
      <Table heads={["agent", "model", "times", "tokens", "duration", "failed", "retries"]}>
        {costs.agents.map((a) => (
          <tr key={a.key}>
            <td className="font-bold text-white">{nameOf(a)}</td>
            <td>{a.model ?? unknown}</td>
            <td>{a.times}</td>
            <td>{a.tokens === undefined ? unknown : compact(a.tokens)}</td>
            <td>{a.ms ? elapsed(a.ms) : "–"}</td>
            <td>{a.failed}</td>
            <td>{a.retries}</td>
          </tr>
        ))}
      </Table>
    </div>
  );
}
