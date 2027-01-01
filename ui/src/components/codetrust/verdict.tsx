import { useState } from "react";
import { type Check, correction, isolationOf, place } from "@/lib/codetrust";
import { DRAFT } from "@/lib/draft";
import { push } from "@/lib/router";
import { BUTTON, HEADS, IsolationMark, ItemMark, Severity, SIDE, StageMark, took, verdictWord } from "./parts";

const EDGE: Record<Check["verdict"], string> = { approved: "border-green text-green", approved_with_warnings: "border-yellow text-yellow", incomplete: "border-yellow text-yellow", rejected: "border-red text-red" };

/** What was seen at each stage, beside what the conversation says. */
export function VerdictView({ check, here, stale }: { check: Check; /** The open conversation is in the same folder. */ here: boolean; /** The files are not the ones that were checked. */ stale: boolean }) {
  const [picked, setPicked] = useState(0);
  const finding = check.findings[picked];
  const ran = isolationOf(check);
  return (
    <>
      <div className="min-w-0 flex-1 overflow-y-auto p-5 text-[13px]">
        {stale && <p className="mb-3 border-l-2 border-yellow pl-2.5">The files changed after this check: it does not tell about what is there now.</p>}
        <div className={`mb-5 flex items-center gap-5 rounded-box border bg-panel px-4 py-3 ${EDGE[check.verdict]}`}>
          <div className="shrink-0">
            <b className="block text-xl uppercase">{verdictWord(check.verdict)}</b>
            {ran && <IsolationMark of={ran} />}
          </div>
          <ul className="min-w-0 text-text">
            {check.reasons.length ? check.reasons.map((r) => <li key={r} className="break-words">{r}</li>) : <li>Every stage ran, and nothing was found.</li>}
          </ul>
        </div>
        <table className="w-full table-fixed text-left align-top [&_td]:px-2.5 [&_td]:py-2 [&_td]:align-top [&_td]:break-words">
          <thead>
            <tr className={HEADS}>
              <th className="w-28">stage</th>
              <th className="w-40">state</th>
              <th>what was seen</th>
              <th className="w-72">how</th>
              <th className="w-20 text-right">took</th>
            </tr>
          </thead>
          <tbody>
            {check.stages.map((s) => (
              <tr key={s.id} className="border-b border-line/50">
                <td className="font-bold text-white capitalize">{s.id}</td>
                <td>
                  <StageMark state={s.state} />
                </td>
                <td>{s.seen}</td>
                <td className="text-dim">
                  {s.how || "–"}
                  {s.isolation && (
                    <span className="block">
                      <IsolationMark of={s.isolation} />
                    </span>
                  )}
                </td>
                <td className="text-right tabular-nums">{took(s.ms)}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {check.delivery && (
          <>
            <h2 className="mt-6 mb-1 font-bold text-white">What was asked for</h2>
            <p className="mb-2 text-xs text-dim">
              Round {check.delivery.round} · done by {check.delivery.model}
              {check.delivery.reviewer ? ` · compared with the request by ${check.delivery.reviewer}, a model: it may send the work back, and never makes a failed test pass` : " · it went back before a reviewer was needed"}
            </p>
            <ul className="space-y-2">
              {check.delivery.items.map((item, i) => (
                <li key={i} className="flex gap-3">
                  <span className="w-28 shrink-0">
                    <ItemMark state={item.state} />
                  </span>
                  <span className="min-w-0 break-words">
                    {item.text}
                    <span className="block text-xs text-dim">{item.proof}</span>
                  </span>
                </li>
              ))}
            </ul>
          </>
        )}
        {check.findings.length > 0 && (
          <>
            <h2 className="mt-6 mb-2 font-bold text-white">Findings</h2>
            <table className="w-full table-fixed text-left [&_td]:truncate [&_td]:px-2.5 [&_td]:py-2">
              <thead>
                <tr className={HEADS}>
                  <th className="w-24">severity</th>
                  <th>finding</th>
                  <th className="w-24">stage</th>
                  <th className="w-64">where</th>
                </tr>
              </thead>
              <tbody>
                {check.findings.map((f, i) => (
                  <tr key={i} onClick={() => setPicked(i)} aria-selected={i === picked} className="cursor-pointer border-b border-line/50 hover:bg-raised aria-selected:bg-selected">
                    <td>
                      <Severity of={f.severity} />
                    </td>
                    <td className="text-white">
                      <button className="max-w-full truncate text-left">{f.title}</button>
                    </td>
                    <td>{f.stage}</td>
                    <td title={place(f)}>{place(f)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </>
        )}
        <h2 className="mt-6 mb-2 font-bold text-white">Files</h2>
        <ul className="space-y-0.5">
          {check.files.map((f) => (
            <li key={f.path} className="flex gap-3">
              <span className="w-20 shrink-0 text-dim">{f.what}</span>
              <span className="min-w-0 truncate">{f.path}</span>
              <span className="text-dim tabular-nums">
                +{f.added} −{f.removed}
              </span>
            </li>
          ))}
        </ul>
      </div>
      <aside aria-label="What was said and seen" className={SIDE}>
        {check.said && (
          <>
            <h2 className="font-bold text-white">What the conversation says</h2>
            <p className="mt-1.5 mb-5 line-clamp-8 border-l-2 border-line pl-2.5 break-words whitespace-pre-wrap text-dim">{check.said}</p>
          </>
        )}
        {finding && (
          <>
            <h2 className="font-bold break-words text-white">{finding.title}</h2>
            <p className="mt-1">
              <Severity of={finding.severity} /> {finding.blocks && <span className="text-dim">· blocks</span>}
            </p>
            {finding.file && <p className="mt-1 break-all">{place(finding)}</p>}
            {finding.evidence && <pre className="mt-2 max-h-96 overflow-auto rounded-box border border-line bg-bg p-3 text-xs whitespace-pre-wrap">{finding.evidence}</pre>}
          </>
        )}
        {check.verdict !== "approved" && (
          <>
            <button disabled={!here} onClick={() => (sessionStorage.setItem(DRAFT, correction(check)), push("/"))} title="Writes the findings in the chat box. Nothing is sent until you send it" className={`mt-5 ${BUTTON}`}>
              Ask for the correction
            </button>
            <p className="mt-2 text-xs text-dim">{here ? "It is written in the chat box of the open conversation. You send it." : "Open a conversation in the folder of this check to ask there."}</p>
          </>
        )}
      </aside>
    </>
  );
}
