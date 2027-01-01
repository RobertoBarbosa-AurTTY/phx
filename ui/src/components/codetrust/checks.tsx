import { type Check, compare, deliveries, type Finding, ISOLATION, type Isolation, isolationOf, type Now, place, previous, STAGES, type Stage, totals } from "@/lib/codetrust";
import { BUTTON, HEADS, IsolationMark, SIDE, StageMark, took, VerdictMark } from "./parts";

const folder = (cwd: string) => cwd.split(/[\\/]/).findLast(Boolean) ?? cwd;
const when = (at: number) => new Date(at).toLocaleString("en-GB", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });

/** What changed and what would run on it; while a check runs, its stages. */
export function Next({ now, running, onIsolation }: { now?: Now; running?: Stage[]; onIsolation: (to: Isolation) => void }) {
  if (running) {
    const at = STAGES[running.length];
    return (
      <ul role="status" className="mb-5 grid grid-cols-3 gap-2.5">
        {STAGES.map((id, i) => (
          <li key={id} className="min-w-0 rounded-box border border-line bg-panel px-3 py-2">
            <span className="block font-bold text-white capitalize">{id}</span>
            {running[i] ? <StageMark state={running[i].state} /> : id === at ? <StageMark state="running" /> : <span className="text-dim">next</span>}
            {running[i] && <span className="block truncate text-xs text-dim" title={running[i].seen}>{running[i].seen}</span>}
            {running[i]?.isolation && <IsolationMark of={running[i].isolation} />}
          </li>
        ))}
      </ul>
    );
  }
  if (!now) return null;
  if (!now.files.length) return <p className="mb-5 text-dim">Nothing changed since the last commit.</p>;
  return (
    <section aria-label="What would be checked" className="mb-5 rounded-box border border-line bg-panel px-4 py-3">
      <p>
        <b className="text-white">{now.files.length === 1 ? "1 file" : `${now.files.length} files`}</b> changed since the last commit. A check runs, on this computer and with the code of the project:
      </p>
      <ul className="mt-1.5 space-y-0.5">
        {now.plan.commands.map((c) => (
          <li key={`${c.stage}${c.dir}${c.line}`}>
            <span className="inline-block w-20 text-dim">{c.stage}</span>
            <span className="text-white">{c.line}</span>
            {c.dir && <span className="text-dim"> in {c.dir}</span>}
          </li>
        ))}
      </ul>
      <p className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line/50 pt-2.5">
        <label className="flex items-center gap-2">
          <span className="text-dim">They run</span>
          <select value={now.isolation} onChange={(e) => onIsolation(e.target.value as Isolation)} title="The same as /isolation in the chat, for every project" className="cursor-pointer rounded border border-line bg-bg px-1.5 py-0.5 text-white">
            {(Object.keys(ISOLATION) as Isolation[]).map((i) => (
              <option key={i} value={i}>
                {ISOLATION[i]}
              </option>
            ))}
          </select>
        </label>
        <span className={`text-xs ${now.isolation === "off" ? "text-red" : "text-dim"}`}>
          {now.isolation === "off" ? "They reach your files and the network: check only code that you would run." : "They write only in the project, and do not see your other files."}
        </span>
      </p>
      {now.problem && <p className="mt-1.5 border-l-2 border-red pl-2.5">They would not run: {now.problem}</p>}
      {now.plan.missing.map(([stage, why]) => (
        <p key={stage + why} className="mt-1.5 border-l-2 border-yellow pl-2.5">
          {stage} · {why}
        </p>
      ))}
    </section>
  );
}

const Group = ({ name, list, color }: { name: string; list: Finding[]; color: string }) =>
  list.length > 0 && (
    <>
      <h3 className={`mt-4 font-bold ${color}`}>
        {list.length} {name}
      </h3>
      <ul className="mt-1 space-y-1.5">
        {list.slice(0, 10).map((f, i) => (
          <li key={i} className="break-words">
            {f.title}
            {f.file && <span className="block text-xs text-dim">{place(f)}</span>}
          </li>
        ))}
      </ul>
      {list.length > 10 && <p className="mt-1 text-dim">and {list.length - 10} more</p>}
    </>
  );

/** Every check, and what became of the findings of the one before. */
export function Checks({ all, check, now, running, onIsolation, onPick, onOpen }: { onIsolation: (to: Isolation) => void; all: Check[]; check?: Check; now?: Now; running?: Stage[]; onPick: (id: string) => void; onOpen: () => void }) {
  const sum = totals(all);
  const models = deliveries(all);
  const before = check && previous(check, all);
  const change = check && before && compare(check, before);
  const ran = check && isolationOf(check);
  const tiles = [
    [sum.approved, "approved"],
    [sum.warnings, "with warnings"],
    [sum.incomplete, "incomplete"],
    [sum.rejected, "rejected"],
    [`${sum.ran} of ${sum.stages}`, "stages that ran"],
  ] as const;
  return (
    <>
      <div className="min-w-0 flex-1 overflow-y-auto p-5 text-[13px]">
        <Next now={now} running={running} onIsolation={onIsolation} />
        {all.length > 0 && (
          <>
            <dl className="mb-5 grid grid-cols-[repeat(auto-fit,minmax(8.5rem,1fr))] gap-2.5">
              {tiles.map(([n, label]) => (
                <div key={label} className="flex flex-col-reverse rounded-box border border-line bg-panel px-3 py-2">
                  <dt className="text-xs text-dim">{label}</dt>
                  <dd className="text-[22px] leading-tight font-bold text-white">{n}</dd>
                </div>
              ))}
            </dl>
            {models.length > 0 && (
              <table aria-label="How each model delivers" className="mb-6 w-full table-fixed text-left [&_td]:truncate [&_td]:px-2.5 [&_td]:py-1.5 [&_td]:tabular-nums">
                <thead>
                  <tr className={HEADS}>
                    <th>who did the work</th>
                    <th className="w-24 text-right">works</th>
                    <th className="w-40 text-right">whole at the first time</th>
                    <th className="w-28 text-right">never finished</th>
                    <th className="w-32 text-right">rounds, on average</th>
                  </tr>
                </thead>
                <tbody>
                  {models.map((m) => (
                    <tr key={m.model} className="border-b border-line/50">
                      <td className="text-white">{m.model}</td>
                      <td className="text-right">{m.works}</td>
                      <td className="text-right">{m.first}</td>
                      <td className={`text-right ${m.unfinished ? "text-red" : ""}`}>{m.unfinished}</td>
                      <td className="text-right">{m.rounds.toFixed(1)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            <table className="w-full table-fixed text-left [&_td]:truncate [&_td]:px-2.5 [&_td]:py-2">
              <thead>
                <tr className={HEADS}>
                  <th className="w-32">when</th>
                  <th className="w-36">folder</th>
                  <th>request</th>
                  <th className="w-32">asked by</th>
                  <th className="w-14 text-right">files</th>
                  <th className="w-20 text-right">findings</th>
                  <th className="w-20 text-right">took</th>
                  <th className="w-60">verdict</th>
                </tr>
              </thead>
              <tbody>
                {all.map((c) => (
                  <tr key={c.id} onClick={() => onPick(c.id)} aria-selected={c.id === check?.id} className="cursor-pointer border-b border-line/50 hover:bg-raised aria-selected:bg-selected">
                    <td className="text-dim">{when(c.at)}</td>
                    <td>
                      {folder(c.cwd)} <span className="text-dim">#{c.number}</span>
                    </td>
                    <td className="text-white">
                      <button onClick={onOpen} className="max-w-full truncate text-left hover:text-accent">
                        {c.request || c.said || "–"}
                      </button>
                    </td>
                    <td>{c.by === "you" ? "you" : c.by === "phx" ? `phx · round ${c.delivery?.round}` : "an agent"}</td>
                    <td className="text-right tabular-nums">{c.files.length}</td>
                    <td className="text-right tabular-nums">{c.findings.length}</td>
                    <td className="text-right tabular-nums">{took(c.ms)}</td>
                    <td>
                      <VerdictMark verdict={c.verdict} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </>
        )}
        {!all.length && !running && <p className="text-dim">No check yet. Ask for one with the button above, or let an agent ask when it ends its work: it needs your permission.</p>}
      </div>
      {check && (
        <aside aria-label="The check" className={SIDE}>
          <h2 className="flex items-center gap-3 text-[15px] font-bold text-white">
            #{check.number} of {folder(check.cwd)}
            <button onClick={onOpen} className={`ml-auto font-normal text-text ${BUTTON}`}>
              See the verdict
            </button>
          </h2>
          <p className="mt-2">
            <VerdictMark verdict={check.verdict} />
          </p>
          {ran && (
            <p className="mt-1">
              <IsolationMark of={ran} />
            </p>
          )}
          {change && before ? (
            <>
              <p className="mt-4 text-dim">Compared with #{before.number}, the one before in this folder:</p>
              <Group name="new" list={change.fresh} color="text-red" />
              <Group name="still there" list={change.still} color="text-yellow" />
              <Group name="resolved" list={change.resolved} color="text-green" />
              <Group name="not looked at again" list={change.unknown} color="text-yellow" />
              {!check.findings.length && !before.findings.length && <p className="mt-2">Neither has findings.</p>}
            </>
          ) : (
            <p className="mt-4 text-dim">It is the first of this folder: there is nothing to compare with.</p>
          )}
        </aside>
      )}
    </>
  );
}
