import { type ReactNode, useCallback, useEffect, useState } from "react";
import * as api from "@/lib/api";
import { type Check, claims, type Isolation, type Now, type Stage } from "@/lib/codetrust";
import type { Ask, EngineState } from "@/lib/engine";
import { useSearchParams } from "@/lib/router";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { Checks } from "./checks";
import { BUTTON } from "./parts";
import { VerdictView } from "./verdict";

const VIEWS = ["checks", "verdict"] as const;
type View = (typeof VIEWS)[number];
const Middle = ({ children }: { children: ReactNode }) => <p role="status" className="grid min-w-0 flex-1 place-items-center p-6 text-center text-dim">{children}</p>;

/** Whether what changed since the last commit was verified, by what ran and not by what an agent says. */
export function CodeTrustPage() {
  const { state, down, ask } = useEngine();
  return <PageFrame current="/codetrust">{state ? <Trust state={state} ask={ask} /> : <Middle>{down ?? ""}</Middle>}</PageFrame>;
}

function Trust({ state, ask }: { state: EngineState; ask: (what: Ask) => Promise<string | undefined> }) {
  const { cwd, busy } = state.tab;
  const [all, setAll] = useState<Check[]>();
  /** Of the folder it was asked about: another one may be open by now. */
  const [asked, setAsked] = useState<{ cwd: string; now?: Now; why?: string }>();
  const [view, setView] = useState<View>("checks");
  /** None: the newest, also when another one ends. */
  const [chosen, setChosen] = useState<string>();
  /** The one a card of the chat points to. */
  const pointed = useSearchParams().get("check");
  const [followed, setFollowed] = useState<string | null>(null);
  if (pointed !== followed) {
    setFollowed(pointed);
    if (pointed) {
      setChosen(pointed);
      setView("verdict");
    }
  }
  const [running, setRunning] = useState<Stage[]>();
  const [error, setError] = useState("");

  const read = useCallback(async () => {
    await Promise.all([
      api.trustHistory().then(setAll, (e) => setError(api.messageOf(e))),
      api.trustNow(cwd).then(
        (now) => setAsked({ cwd, now }),
        (e) => setAsked({ cwd, why: api.messageOf(e) }),
      ),
    ]);
  }, [cwd]);
  // An answer that ended may have changed files, or asked for a check.
  useEffect(() => {
    void read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [read, busy]);

  const here = asked?.cwd === cwd ? asked : undefined;
  const check = all?.find((c) => c.id === chosen) ?? all?.[0];
  const isolate = async (to: Isolation) => {
    setError((await ask({ do: "submit", tab: state.tab.id, text: `/isolation ${to}` })) ?? "");
    await read();
  };
  const run = async () => {
    const { request, said } = claims(state.blocksOf === state.tab.id ? state.blocks : []);
    setError("");
    setView("checks");
    setRunning([]);
    try {
      const id = await api.trustCheck(cwd, request, said, (stage) => setRunning((old) => [...(old ?? []), stage]));
      await read();
      setChosen(id);
      setView("verdict");
    } catch (e) {
      setError(api.messageOf(e));
    }
    setRunning(undefined);
  };

  if (!all) return <Middle>{error || "Reading the checks…"}</Middle>;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 border-b border-line px-5 pt-3 text-[13px]">
        <div className="flex h-7 items-center gap-3">
          <h1 className="text-[15px] font-bold text-white">CodeTrust</h1>
          <span className="min-w-0 truncate text-dim">{cwd}</span>
          <p role="status" className="ml-auto min-w-0 truncate text-xs text-red" title={error || here?.why}>{error || here?.why}</p>
          {running ? (
            <button onClick={() => void api.trustStop()} title="Ends what is running. Nothing is kept" className={`text-red ${BUTTON}`}>
              Stop
            </button>
          ) : (
            <button onClick={() => void run()} disabled={busy || !here?.now?.files.length} title={busy ? "The conversation is still working: wait for it to end" : "Runs the commands below on what changed since the last commit"} className={BUTTON}>
              Check my changes
            </button>
          )}
        </div>
        <nav aria-label="Views" className="mt-1.5 flex gap-5">
          {VIEWS.map((v) => (
            <button key={v} aria-current={v === view ? "page" : undefined} onClick={() => setView(v)} className="border-b-2 border-transparent pb-1.5 text-dim capitalize hover:text-text aria-[current=page]:border-accent aria-[current=page]:font-bold aria-[current=page]:text-white">
              {v}
            </button>
          ))}
        </nav>
      </div>
      <div className="flex min-h-0 flex-1">
        {view === "checks" && <Checks all={all} check={check} now={here?.now} running={running} onIsolation={(to) => void isolate(to)} onPick={setChosen} onOpen={() => setView("verdict")} />}
        {view === "verdict" && (check ? <VerdictView key={check.id} check={check} here={check.cwd === cwd} stale={check.cwd === cwd && !!here?.now && here.now.mark !== check.mark} /> : <Middle>No check yet.</Middle>)}
      </div>
      <footer className="flex h-[30px] shrink-0 items-center gap-6 overflow-hidden border-t border-line px-5 text-xs whitespace-nowrap text-dim">
        <span>A stage that did not run never counts as passed</span>
        <span>Approved means that these checks found nothing, not that the code is correct</span>
      </footer>
    </div>
  );
}
