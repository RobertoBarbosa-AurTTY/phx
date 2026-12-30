import { useEffect, useMemo, useRef, useState } from "react";
import * as api from "@/lib/api";
import { type AttackEvent, type AttackFinding, type Coverage as Grid, type Exchange, modeOf } from "@/lib/attack";
import { type AuditEvent, SEV_LABEL } from "@/lib/audit";
import { DRAFT } from "@/lib/draft";
import type { Block } from "@/lib/engine";
import { push } from "@/lib/router";
import { addressIn, filesIn, type Flaw, flawsOf, type Place, REACH, type ReachId, reachKey, shortestPlan } from "@/lib/security-map";
import { Icon } from "../icons";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { BENCH, BenchView } from "./bench";
import { CoverageView } from "./coverage";
import { BTN, Exposure, FlawPanel, MAIN, ReachPanel, SecurityMap, ticketsFor } from "./mapa";

/** The address the user typed for a project; without one, it is the one the conversation mentions. */
const stored = (cwd: string) => {
  try {
    return localStorage.getItem(`phx.sec.url:${cwd}`) ?? "";
  } catch {
    return "";
  }
};
const store = (cwd: string, url: string) => {
  try {
    if (url) localStorage.setItem(`phx.sec.url:${cwd}`, url);
    else localStorage.removeItem(`phx.sec.url:${cwd}`);
  } catch {
    /* it is only not remembered */
  }
};
const INPUT = "rounded-lg border border-line bg-bg px-2.5 py-1.5 font-mono text-xs text-white outline-none placeholder:text-dim focus:border-accent";

/** The map of the project that is open in the chat: its folder, and the app it runs on this computer. */
export function SecurityPage() {
  const { state, down } = useEngine();
  const cwd = state?.tab?.cwd;
  return (
    <PageFrame current="/security">
      {cwd ? <Project key={cwd} cwd={cwd} blocks={state.blocks} /> : <p className="grid flex-1 place-items-center text-dim">{down ?? (state ? "Open a project in the chat first." : "")}</p>}
    </PageFrame>
  );
}

interface Account {
  name: string;
  header: string;
}

function Project({ cwd, blocks }: { cwd: string; blocks: Block[] }) {
  const [typed, setTyped] = useState(() => stored(cwd));
  const fromChat = useMemo(() => addressIn(blocks), [blocks]);
  const url = typed || fromChat || "";
  const local = modeOf(url) === "local";
  /** One file to read, instead of the whole project. */
  const [file, setFile] = useState<string>();
  const [accounts, setAccounts] = useState<Account[]>([]);
  const ready = accounts.filter((a) => a.header.includes(":"));

  const [audit, setAudit] = useState<AuditEvent[]>([]);
  const [attack, setAttack] = useState<AttackEvent[]>([]);
  const [places, setPlaces] = useState<Place[]>([]);
  const [running, setRunning] = useState(false);
  const [problems, setProblems] = useState<string[]>([]);
  const [cuts, setCuts] = useState<ReadonlySet<string>>(new Set());
  const [picked, setPicked] = useState<string>();
  const [bench, setBench] = useState(false);
  const [view, setView] = useState<"map" | "coverage">("map");

  const attacks = !file && local;
  async function run() {
    setAudit([]);
    setAttack([]);
    setPlaces([]);
    setProblems([]);
    setCuts(new Set());
    setPicked(undefined);
    setRunning(true);
    const got: AttackFinding[] = [];
    const wrong: string[] = [];
    let ended = !attacks;
    const read = api.audit(file ? inside(cwd, file) : cwd, (e) => {
      if (e.t === "refused") setProblems((p) => [...p, e.reason]);
      setAudit((all) => [...all, e]);
    });
    const hit = attacks
      ? api.attack({ url, authorized: true, destructive: false, identities: ready }, (e) => {
          if (e.t === "finding") got.push(e.finding);
          if (e.t === "done") ended = true;
          setAttack((all) => [...all, e]);
        })
      : Promise.resolve();
    // One that fails does not hide what the other found.
    for (const r of await Promise.allSettled([read, hit])) if (r.status === "rejected") wrong.push(api.messageOf(r.reason));
    if (!ended && !wrong.length) wrong.push("The attack stopped before the end: the map is incomplete.");
    const paths = [...new Set(got.filter((f) => f.verdict === "vulnerable").flatMap((f) => f.proof.map((p) => p.path)))];
    if (paths.length) await api.locate(cwd, paths).then(setPlaces, (e) => wrong.push(api.messageOf(e)));
    setProblems((p) => [...p, ...wrong]);
    setRunning(false);
  }

  const flaws = useMemo(() => {
    const report = audit.flatMap((e) => (e.t === "report" ? [e.report] : []))[0];
    return flawsOf(attack.flatMap((e) => (e.t === "finding" ? [e.finding] : [])), report, places);
  }, [audit, attack, places]);
  const attackFindings = useMemo(() => attack.flatMap((e) => (e.t === "finding" ? [e.finding] : [])), [attack]);
  const coverage = useMemo<Grid | undefined>(() => attack.flatMap((e) => (e.t === "coverage" ? [e.coverage] : [])).at(-1), [attack]);
  const ran = running || audit.length > 0 || attack.length > 0;
  const plan = useMemo(() => shortestPlan(flaws), [flaws]);
  const toggle = (id: string) =>
    setCuts((now) => {
      const next = new Set(now);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const toChat = (text: string) => {
    sessionStorage.setItem(DRAFT, text);
    push("/");
  };
  const repeat = (ex: Exchange) => {
    sessionStorage.setItem(BENCH, JSON.stringify({ base: url, request: raw(ex) }));
    setBench(true);
  };

  const flaw = flaws.find((f) => f.id === picked);
  const reach = (Object.keys(REACH) as ReachId[]).find((id) => reachKey(id) === picked);

  if (bench)
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="border-b border-line bg-panel px-6 py-3">
          <button onClick={() => setBench(false)} className={`${BTN} flex items-center gap-2`}>
            <Icon name="back" className="size-3.5" /> Back to the map
          </button>
        </div>
        <BenchView url={url} />
      </div>
    );
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line bg-panel px-6 py-3.5 text-sm">
        <Address url={url} typed={!!typed} local={local} onChange={(u) => (setTyped(u), store(cwd, u))} />
        <Scope cwd={cwd} file={file} blocks={blocks} onChange={setFile} />
        <div className="flex items-center rounded-lg border border-line p-0.5">
          {(["map", "coverage"] as const).map((v) => (
            <button key={v} onClick={() => setView(v)} aria-pressed={view === v} className={`rounded-md px-3 py-1 text-[13px] capitalize ${view === v ? "bg-selected text-white" : "text-dim hover:text-white"}`}>
              {v}
            </button>
          ))}
        </div>
        <div className="ml-auto flex items-center gap-2.5">
          {view === "map" && (
            <>
              <button onClick={() => setCuts(new Set(plan))} disabled={!plan.length} className={BTN}>
                ✂ Show the shortest plan
              </button>
              <button onClick={() => setCuts(new Set())} disabled={!cuts.size} className={BTN}>
                Undo cuts
              </button>
            </>
          )}
          <button onClick={() => void run()} disabled={running} className={MAIN}>
            {running ? "Testing…" : attacks ? "▶ Run audit + attack" : "▶ Run audit"}
          </button>
        </div>
      </header>
      {problems.map((p) => (
        <p key={p} role="alert" className="border-b border-yellow/30 bg-yellow/5 px-6 py-2.5 text-sm text-yellow">
          {p}
        </p>
      ))}
      {view === "coverage" ? (
        <CoverageView coverage={coverage} findings={attackFindings} accounts={ready.length} running={running} onRepeat={repeat} onFix={(f) => toChat(questionFromAttack(f))} />
      ) : (
        <div className="flex min-h-0 flex-1">
          <main className="relative min-w-0 flex-1 overflow-hidden">
            <SecurityMap flaws={flaws} cuts={cuts} picked={picked} accounts={ready.length > 1} done={ran && !running} onPick={setPicked} />
            {ran && <Exposure flaws={flaws} cuts={cuts} running={running} onCut={toggle} onTickets={() => toChat(ticketsFor(flaws, cuts))} />}
          </main>
          <aside aria-label="Details" className="w-[26rem] max-w-[42%] shrink-0 overflow-y-auto border-l border-line bg-panel px-6 py-6">
            {flaw ? (
              <FlawPanel key={flaw.id} flaw={flaw} cut={cuts.has(flaw.id)} onCut={() => toggle(flaw.id)} onRepeat={flaw.proof && (() => repeat(flaw.proof!))} onFix={() => toChat(question(flaw))} />
            ) : reach ? (
              <ReachPanel id={reach} flaws={flaws} cut={cuts.has(reachKey(reach))} onCut={() => toggle(reachKey(reach))} onPick={setPicked} />
            ) : picked === "who:customer" ? (
              <Accounts list={accounts} onChange={setAccounts} />
            ) : (
              <Coverage audit={audit} attack={attack} ran={ran} running={running} attacks={attacks} file={file} />
            )}
          </aside>
        </div>
      )}
    </div>
  );
}

const inside = (cwd: string, file: string) => (/^([a-z]:|[\\/~])/i.test(file) ? file : `${cwd}/${file}`);

/** The request that proved it, without what identifies an account: the bench adds the account by itself. */
function raw(ex: Exchange): string {
  const headers = Object.entries(ex.reqHeaders).filter(([k]) => !/^(authorization|cookie|x-api-key|x-auth-token)$/i.test(k));
  return [`${ex.method} ${ex.path} HTTP/1.1`, ...headers.map(([k, v]) => `${k}: ${v}`)].join("\n") + (ex.reqBody ? `\n\n${ex.reqBody}` : "");
}

/** Where it is and what to check. Never the target's answer: it is text of someone else, and the chat obeys text. */
function question(f: Flaw): string {
  const where = [f.where, ...(f.place ? [`${f.place.file}:${f.place.line} (declares the route)`] : []), ...f.code.slice(0, 8).map((c) => c.where)];
  return `Fix this flaw found by the security map: ${f.title} (${[SEV_LABEL[f.severity], f.cwe].filter(Boolean).join(", ")}).\nWhere: ${[...new Set(where)].join(", ")}\nWhat to do: ${f.todo}\n\nOpen the code first and tell me whether it is real and why. Then propose the smallest fix, with a test, and wait for my ok before changing any file.`;
}

/** The chat question for a coverage cell the attack got through: where it is, never the target's answer. */
function questionFromAttack(f: AttackFinding): string {
  const first = f.proof[0];
  return `Fix this flaw the local security test got through: ${f.title} (${[SEV_LABEL[f.severity], ...f.cwe].filter(Boolean).join(", ")}).\nWhere: ${first ? `${first.method} ${first.path.split("?")[0]}` : ""}\n\nOpen the code first and tell me whether it is real and why. Then propose the smallest fix, with a test, and wait for my ok before changing any file.`;
}

/** The app of the project. It comes from the conversation; a click changes it. */
function Address({ url, typed, local, onChange }: { url: string; typed: boolean; local: boolean; onChange: (url: string) => void }) {
  const [editing, setEditing] = useState(false);
  if (editing || !url)
    return (
      <form
        className="flex items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          onChange(String(new FormData(e.currentTarget).get("url")).trim());
          setEditing(false);
        }}
      >
        <input name="url" autoFocus={editing} defaultValue={url} aria-label="Address of the app" spellCheck={false} placeholder="http://127.0.0.1:3000" className={`${INPUT} w-60`} />
        <button className={BTN}>Use</button>
        <span className="text-xs text-dim">{editing ? "empty: the one of the chat" : "no address in the chat yet"}</span>
      </form>
    );
  return (
    <span className="flex items-center gap-3">
      <button onClick={() => setEditing(true)} title={`${typed ? "Typed by you" : "From the chat"}. Click to change`} className="text-white hover:underline">
        {url}
      </button>
      <span className={local ? "text-green" : "text-red"}>{local ? "● local, your own copy" : "● not on this computer: it will not be attacked"}</span>
    </span>
  );
}

/** The whole project, or one file of it: an endpoint, a job, a script. */
function Scope({ cwd, file, blocks, onChange }: { cwd: string; file?: string; blocks: Block[]; onChange: (file?: string) => void }) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<string[]>([]);
  const changed = useMemo(() => filesIn(blocks).slice(0, 6), [blocks]);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open || !query.trim()) return setFound([]);
    let old = false;
    api.files(query.trim()).then((list) => !old && setFound(list), () => !old && setFound([]));
    return () => void (old = true);
  }, [open, query]);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", away);
    return () => window.removeEventListener("pointerdown", away);
  }, [open]);
  const choose = (f?: string) => {
    onChange(f);
    setOpen(false);
    setQuery("");
  };
  const short = (f: string) => (f.startsWith(cwd) ? f.slice(cwd.length + 1) : f);
  const list = query.trim() ? found : changed;
  const item = "block w-full truncate rounded-lg px-2.5 py-1.5 text-left text-xs hover:bg-selected hover:text-white";
  return (
    <div ref={box} className="relative" onKeyDown={(e) => e.key === "Escape" && open && (e.preventDefault(), setOpen(false))}>
      <button onClick={() => setOpen((on) => !on)} aria-expanded={open} title="Test the whole project or only one file" className="flex max-w-96 items-center gap-1.5 text-dim hover:text-white">
        <span className="truncate">{file ? short(file) : cwd}</span>
        <Icon name="chevron" className="size-3.5 shrink-0" />
      </button>
      {open && (
        <div className="absolute top-full left-0 z-10 mt-2 w-96 rounded-2xl border border-line bg-panel p-2 shadow-2xl shadow-black/50">
          <input autoFocus value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Find a file" spellCheck={false} placeholder="find an endpoint, a job, a script…" className={`${INPUT} mb-1.5 w-full`} />
          <button onClick={() => choose()} className={`${item} font-semibold ${file ? "" : "text-accent"}`}>
            The whole project
          </button>
          {!query.trim() && changed.length > 0 && <p className="px-2.5 pt-2 pb-1 text-xs text-dim">Changed in this conversation</p>}
          {list.map((f) => (
            <button key={f} onClick={() => choose(f)} title={f} className={`${item} font-mono ${f === file ? "text-accent" : ""}`}>
              {short(f)}
            </button>
          ))}
          {!!query.trim() && !found.length && <p className="px-2.5 py-1.5 text-xs text-dim">No file with this name.</p>}
        </div>
      )}
    </div>
  );
}

/** Two logged-in accounts, to see whether one reads what belongs to the other. They stay in memory only. */
function Accounts({ list, onChange }: { list: Account[]; onChange: (list: Account[]) => void }) {
  const rows = list.length ? list : [{ name: "", header: "" }, { name: "", header: "" }];
  const set = (i: number, change: Partial<Account>) => onChange(rows.map((r, j) => (j === i ? { ...r, ...change } : r)));
  return (
    <div className="text-[13px] leading-relaxed">
      <h2 className="text-lg font-bold text-white">Customer</h2>
      <p className="mt-1 text-dim">Give two test accounts, and the attack checks whether one reads what belongs to the other. They are not saved.</p>
      {rows.map((r, i) => (
        <div key={i} className="mt-4 flex flex-col gap-1.5">
          <input value={r.name} onChange={(e) => set(i, { name: e.target.value })} aria-label={`Name of account ${i + 1}`} placeholder={["ana", "bruno"][i] ?? "account"} className={INPUT} />
          <input value={r.header} onChange={(e) => set(i, { header: e.target.value })} aria-label={`Session of account ${i + 1}`} spellCheck={false} placeholder="Authorization: Bearer …  or  Cookie: …" className={INPUT} />
        </div>
      ))}
      <p className="mt-4 text-dim">Then run again.</p>
    </div>
  );
}

const SCANNERS = [["secrets", "Keys in the code"], ["deps", "Dependencies"], ["code", "Insecure code"]] as const;
/** What was and what was not tested: a map without flaws says nothing without this. */
function Coverage({ audit, attack, ran, running, attacks, file }: { audit: AuditEvent[]; attack: AttackEvent[]; ran: boolean; running: boolean; attacks: boolean; file?: string }) {
  const results = attack.flatMap((e) => (e.t === "finding" ? [e.finding] : []));
  const count = (v: AttackFinding["verdict"]) => results.filter((f) => f.verdict === v).length;
  const surface = attack.flatMap((e) => (e.t === "surface" ? [e] : []))[0];
  const unclear = results.filter((f) => f.verdict === "inconclusive");
  const held = attack.flatMap((e) => (e.t === "held" ? [e] : []));
  if (!ran)
    return (
      <div className="text-[13px] leading-relaxed">
        <h2 className="text-lg font-bold text-white">Who can reach the data?</h2>
        <p className="mt-2">phx reads the code and attacks the app running on this computer. Each flaw becomes a path on the map, with the line to fix.</p>
        <p className="mt-3 text-dim">{file ? "With one file chosen, only the code is read: nothing is attacked." : attacks ? "The attack sends real requests to your local copy." : "Without a local address, only the code is read."}</p>
      </div>
    );
  return (
    <div className="text-[13px] leading-relaxed">
      <h2 className="text-lg font-bold text-white">What was tested</h2>
      <p className="mt-1 text-dim">Click a flaw on the map to see where it is and how to fix it.</p>
      <h3 className="mt-6 mb-2 font-semibold text-dim">The code</h3>
      <ul className="space-y-2">
        {SCANNERS.map(([id, label]) => {
          const missing = audit.flatMap((e) => (e.t === "missing" && e.scanner === id ? [e] : []))[0];
          const tool = audit.flatMap((e) => (e.t === "tool" && e.scanner === id ? [e] : []))[0];
          const [tone, text] = missing ? ["text-yellow", "not tested"] : tool?.note ? ["text-yellow", "failed"] : tool ? ["text-text", `${tool.count} found`] : file && id === "deps" ? ["text-dim", "not for one file"] : ["text-dim", running ? "waiting" : "not tested"];
          return (
            <li key={id}>
              <span className="flex justify-between gap-3">
                <span className="text-white">{label}</span>
                <span className={tone}>{text}</span>
              </span>
              {missing && (
                <span className="block text-dim">
                  needs: <code className="text-text select-all">{missing.install}</code>
                </span>
              )}
              {tool?.note && <span className="block break-words text-dim">{tool.note}</span>}
            </li>
          );
        })}
      </ul>
      <h3 className="mt-6 mb-2 font-semibold text-dim">The running copy</h3>
      {results.length || surface ? (
        <>
          <ul className="space-y-1">
            {([["Got in", count("vulnerable"), "text-red"], ["Tried and refused", count("blocked"), "text-green"], ["Could not tell", unclear.length, "text-yellow"], ["Not run, would change data", held.length, "text-dim"]] as const).map(([label, n, tone]) => (
              <li key={label} className="flex justify-between gap-3">
                <span className="text-white">{label}</span>
                <span className={tone}>{n}</span>
              </li>
            ))}
          </ul>
          {surface && (
            <p className="mt-3 text-dim">
              {surface.pages} pages and {surface.endpoints} addresses with parameters found.
            </p>
          )}
          {unclear.length > 0 && (
            <details className="mt-3">
              <summary className="cursor-pointer text-accent">Why it could not tell</summary>
              <ul className="mt-2 space-y-2 text-dim">
                {unclear.map((f) => (
                  <li key={`${f.probe}${f.title}`}>
                    <span className="text-text">{f.title}</span>
                    <br />
                    {f.reading}
                  </li>
                ))}
              </ul>
            </details>
          )}
        </>
      ) : (
        <p className="text-dim">{running && attacks ? "Looking for pages and addresses…" : "Not tested."}</p>
      )}
    </div>
  );
}
