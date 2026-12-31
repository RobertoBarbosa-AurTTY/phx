import { imageById } from "@/lib/api";
import { type ReactNode, memo, useState } from "react";
import type { Ask, Block, Diff, ToolBlock } from "@/lib/engine";
import { Link } from "@/lib/router";
import { Icon } from "../icons";
import { ListenButton } from "./listen-button";
import { Team } from "./team";
import { CopyButton, Prose } from "./markdown";

export type DoAsk = (what: Ask) => void;
type Of<K extends Block["kind"]> = Extract<Block, { kind: K }>;

const time = (at?: number) => (at ? new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }) : "");
const seconds = (ms: number) => (ms < 1000 ? `${ms}ms` : ms < 60_000 ? `${(ms / 1000).toFixed(1)}s` : `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`);

/** The part of a tool call that says what it is about. */
function about(b: ToolBlock): string {
  const i = b.input;
  const first = i.command ?? i.file_path ?? i.notebook_path ?? i.pattern ?? i.query ?? i.url ?? i.description ?? i.title ?? i.skill ?? Object.values(i).find((v) => typeof v === "string");
  return typeof first === "string" ? first.split("\n")[0]! : "";
}
/** mcp__library__library_search → library · library search */
const toolName = (name: string) => name.replace(/^mcp__(.+?)__/, "$1 · ").replaceAll("_", " ");

export function DiffView({ diff }: { diff: Diff }) {
  let line = diff.startLine;
  const rows: [string, string, number | ""][] = [];
  if (diff.before !== undefined) rows.push([" ", diff.before, line - 1]);
  diff.removed.forEach((t, i) => rows.push(["-", t, line + i]));
  diff.added.forEach((t) => rows.push(["+", t, line++]));
  if (diff.after !== undefined) rows.push([" ", diff.after, line]);
  return (
    <div className="overflow-hidden rounded-box border border-line">
      <p className="flex gap-3 border-b border-line bg-raised px-3 py-1 text-xs">
        <span className="min-w-0 truncate text-text" title={diff.file}>
          {diff.file}
        </span>
        <span className="ml-auto text-green">+{diff.added.length + (diff.hidden || 0)}</span>
        <span className="text-red">−{diff.removed.length}</span>
      </p>
      <pre tabIndex={0} className="max-h-80 overflow-auto py-1 text-xs leading-5">
        <code className="block w-max min-w-full">
          {rows.map(([sign, text, n], i) => (
            <span key={i} className={`block pr-3 ${sign === "+" ? "bg-green/10 text-green" : sign === "-" ? "bg-red/10 text-red" : "text-dim"}`}>
              <span aria-hidden className="inline-block w-11 pr-2 text-right text-dim/70 select-none">
                {n}
              </span>
              {sign} {text}
            </span>
          ))}
          {diff.hidden > 0 && <span className="block px-3 text-dim">… {diff.hidden} more lines</span>}
        </code>
      </pre>
    </div>
  );
}

const STATUS = { running: ["loading", "animate-spin text-accent motion-reduce:animate-none"], ok: ["check", "text-green"], error: ["close", "text-red"], denied: ["close", "text-yellow"] } as const;

const Tool = memo(function Tool({ b, open: wanted }: { b: ToolBlock; open: boolean }) {
  const [chosen, setOpen] = useState<boolean>();
  const open = chosen ?? wanted;
  const [icon, color] = STATUS[b.status];
  const input = b.diff ? "" : b.name === "Bash" ? String(b.input.command ?? "") : Object.keys(b.input).length ? JSON.stringify(b.input, null, 2) : "";
  return (
    <li>
      <button onClick={() => setOpen(!open)} aria-expanded={open} className="group -mx-1.5 flex w-[calc(100%+0.75rem)] items-center gap-2 rounded px-1.5 py-0.5 text-left text-dim hover:bg-raised">
        <Icon name={icon} className={`size-3.5 ${color}`} />
        <span className="shrink-0 font-bold text-text">{toolName(b.name)}</span>
        <span className="min-w-0 truncate">{about(b)}</span>
        <span className="ml-auto shrink-0 pl-2 text-xs">{b.undone ? "undone" : b.status === "denied" ? "denied" : b.durationMs !== undefined ? seconds(b.durationMs) : ""}</span>
      </button>
      {b.judged && (
        <p className={`ml-[1.375rem] flex items-start gap-1.5 text-xs ${b.judged.allowed ? "text-dim" : "text-yellow"}`}>
          <Icon name="reviewer" className="mt-0.5 size-3.5" />
          <span className="min-w-0 break-words">
            {b.judged.allowed ? "approved" : "refused"} by {b.judged.by}: {b.judged.why}
          </span>
        </p>
      )}
      {b.diff && (
        <div className={`my-1.5 ml-[1.375rem] ${b.undone ? "opacity-45" : ""}`}>
          <DiffView diff={b.diff} />
        </div>
      )}
      {open && (
        <div className="my-1.5 ml-[1.375rem] space-y-1.5 text-xs">
          {input && (
            <pre tabIndex={0} className="max-h-60 overflow-auto rounded-box border border-line bg-panel p-2.5 break-words whitespace-pre-wrap">
              {input}
            </pre>
          )}
          {b.result && (
            <pre tabIndex={0} className={`max-h-80 overflow-auto rounded-box border border-line bg-panel p-2.5 break-words whitespace-pre-wrap ${b.status === "error" ? "text-red" : "text-dim"}`}>
              {b.result}
            </pre>
          )}
        </div>
      )}
    </li>
  );
});

/** Everything up to the last tool call, in one line as in phx: "8 actions · Read ×5 · Bash ×3 … ✓ 12.4s". Open, it shows the messages in between too. */
function Folded({ list }: { list: Answer[] }) {
  const [open, setOpen] = useState(false);
  const tools = list.filter((b) => b.kind === "tool");
  const running = tools.findLast((b) => b.status === "running");
  const wrong = tools.filter((b) => b.status === "error" || b.status === "denied").length;
  const count = new Map<string, number>();
  for (const b of tools) count.set(toolName(b.name), (count.get(toolName(b.name)) ?? 0) + 1);
  return (
    <div>
      <button onClick={() => setOpen(!open)} aria-expanded={open} className="-mx-1.5 flex w-[calc(100%+0.75rem)] items-center gap-2 rounded px-1.5 py-0.5 text-left text-dim hover:bg-raised hover:text-text">
        <Icon name="next" className={`size-3.5 ${open ? "rotate-90" : ""}`} />
        <span className="min-w-0 truncate">
          <b className="text-text">
            {tools.length} action{tools.length > 1 ? "s" : ""}
          </b>
          {[...count].map(([name, n]) => ` · ${name}${n > 1 ? ` ×${n}` : ""}`)}
        </span>
        {running ? (
          <span className="ml-auto flex max-w-[45%] items-center gap-1.5 text-xs text-yellow">
            <Icon name="loading" className="size-3.5 animate-spin motion-reduce:animate-none" />
            <span className="truncate">
              {toolName(running.name)} {about(running)}
            </span>
          </span>
        ) : (
          <span className={`ml-auto shrink-0 text-xs ${wrong ? "text-red" : "text-green"}`}>
            {wrong ? `${wrong} failed · ` : "✓ "}
            {seconds(tools.reduce((n, b) => n + (b.durationMs ?? 0), 0))}
          </span>
        )}
      </button>
      {open && (
        <div className="mt-2">
          <Parts list={list} open={false} />
        </div>
      )}
    </div>
  );
}
/** Texts and tools in the order they came. */
function Parts({ list, open }: { list: Answer[]; open: boolean }) {
  return (
    <ul className="space-y-1.5">
      {list.map((b) =>
        b.kind === "tool" ? (
          <Tool key={b.id} b={b} open={open} />
        ) : b.text.trim() ? (
          <li key={b.id} className="py-1.5">
            <Prose text={b.text} />
          </li>
        ) : null,
      )}
    </ul>
  );
}

/** What was said with who, when and what can be done above it: the user's on the right, the model's on the left, as in phx. */
function Entry({ mine, who, tone, at, aside, actions, end, children }: { mine?: boolean; who: string; tone: string; at?: number; aside?: boolean; actions?: ReactNode; end?: ReactNode; children: ReactNode }) {
  return (
    <article className={`group/msg flex flex-col ${mine ? "items-end" : "items-start"}`}>
      <header className={`flex h-7 max-w-full items-center gap-1.5 px-1 text-xs text-dim ${mine ? "" : WIDE}`}>
        {mine && <Hidden>{actions}</Hidden>}
        <span className={`truncate font-bold ${tone}`}>{who}</span>
        {at && <time>· {time(at)}</time>}
        {aside && <span className="text-yellow">· aside</span>}
        {!mine && <Hidden>{actions}</Hidden>}
        {end && <span className="ml-auto">{end}</span>}
      </header>
      <div className={`min-w-0 rounded-xl px-4 py-3 ${mine ? "max-w-[min(72%,60rem)] bg-bubble-user max-sm:max-w-[88%]" : `bg-bubble-claude ${WIDE}`}`}>{children}</div>
    </article>
  );
}
const Hidden = ({ children }: { children?: ReactNode }) => <span className="flex opacity-0 transition-opacity group-focus-within/msg:opacity-100 group-hover/msg:opacity-100">{children}</span>;
/** The width of an answer: a little short of the right side, where the user's messages are. */
const WIDE = "w-full max-w-[76rem] sm:w-[calc(100%-3rem)]";

const User = memo(function User({ b, onReply, onEdit }: { b: Of<"user">; onReply: (b: Block) => void; onEdit?: (b: Of<"user">) => void }) {
  return (
    <Entry
      mine
      who={b.text.startsWith(FROM_CHECK) ? "phx" : "you"}
      tone="text-blue"
      at={b.at}
      aside={b.aside}
      actions={
        <>
          {onEdit && b.uuid && (
            <button onClick={() => onEdit(b)} aria-label="Edit this message" title="Edit and send again" className="group rounded p-1 hover:bg-selected">
              <Icon name="edit" glow="accent" className="size-3.5" />
            </button>
          )}
          <button onClick={() => onReply(b)} aria-label="Reply to this message" title="Reply" className="group rounded p-1 hover:bg-selected">
            <Icon name="reply" glow="accent" className="size-3.5" />
          </button>
        </>
      }
    >
      {b.reply && (
        <p className="mb-1.5 truncate border-l-2 border-accent pl-2 text-xs text-dim">
          <b className="text-text">{b.reply.author}</b> {b.reply.excerpt}
        </p>
      )}
      <p className="text-sm leading-6 break-words whitespace-pre-wrap text-white">{b.text}</p>
      {b.images && b.images.length > 0 && (
        <div className="mt-2 flex flex-wrap gap-2">
          {b.images.map((id, i) => (
            <a key={i} href={imageById(id)} target="_blank" rel="noreferrer">
              <img src={imageById(id)} alt="Picture sent" className="max-h-56 rounded border border-line" />
            </a>
          ))}
        </div>
      )}
    </Entry>
  );
});

const Shell = memo(function Shell({ b }: { b: Of<"shell"> }) {
  return (
    <div className="overflow-hidden rounded-box border border-line text-xs">
      <p className="flex items-center gap-2 border-b border-line bg-raised px-3 py-1">
        <span className="font-bold text-yellow">$</span>
        <code className="min-w-0 truncate text-white">{b.command}</code>
        <span className={`ml-auto ${b.exitCode ? "text-red" : "text-green"}`}>{b.exitCode ? `exit ${b.exitCode}` : "ok"}</span>
      </p>
      <pre tabIndex={0} className="max-h-80 overflow-auto p-3 break-words whitespace-pre-wrap">
        {b.output}
      </pre>
    </div>
  );
});

const STEP = { pending: ["circle", "text-dim"], running: ["loading", "animate-spin text-accent motion-reduce:animate-none"], ok: ["check", "text-green"], fail: ["close", "text-red"], skipped: ["minus", "text-dim"] } as const;
const DELIVERY = {
  checking: ["checking…", "text-dim"],
  ask: ["may it run?", "text-yellow"],
  back: ["sent back", "text-yellow"],
  done: ["delivered", "text-green"],
  failed: ["not finished", "text-red"],
  waiting: ["waiting for you", "text-yellow"],
  stopped: ["not checked", "text-dim"],
} as const;
const MARK = {
  ok: ["done", "text-green"],
  warn: ["warning", "text-yellow"],
  fail: ["close", "text-red"],
  unknown: ["minus", "text-yellow"],
  note: ["minus", "text-dim"],
} as const;

/** How a message that phx sent, and not the user, begins (`SENT_BACK` in crates/domain/src/state.rs). */
const FROM_CHECK = "↩ phx sent the work back";

/** What was asked for and what became of it, when the model says it is done. */
function Delivery({ b, ask }: { b: Of<"delivery">; ask: DoAsk }) {
  const [word, color] = b.state === "done" && b.unsure ? (["not all verified", "text-yellow"] as const) : DELIVERY[b.state];
  const notes = b.lines.filter((l) => l.mark === "note");
  const button = (what: string, label: string, look: string) => (
    <button onClick={() => ask({ do: "action", id: `delivery:${what}:${b.id}` })} className={`rounded px-3 py-1 ${look}`}>
      {label}
    </button>
  );
  return (
    <section aria-label={`Delivery check, round ${b.round}`} className="rounded-box border border-line p-3">
      <h3 className="flex items-center gap-2 font-bold text-white">
        <Icon name={b.state === "checking" ? "loading" : "done"} className={b.state === "checking" ? "animate-spin text-blue motion-reduce:animate-none" : "text-purple"} /> Delivery
        {b.round > 1 && <span className="font-normal text-dim">round {b.round}</span>}
        <span role="status" className={`ml-auto text-xs font-normal ${color}`}>{word}</span>
      </h3>
      {b.title && <p className="mt-1.5 break-words">{b.title}</p>}
      {b.commands.map((c) => (
        <p key={c} className="mt-1 break-all">
          <span className="text-yellow">$ </span>
          {c}
        </p>
      ))}
      <ul className="mt-2 space-y-1">
        {b.lines.map((l, i) =>
          l.mark === "note" ? null : (
            <li key={i} className="flex items-start gap-2">
              <Icon name={MARK[l.mark][0]} className={`mt-0.5 size-3.5 shrink-0 ${MARK[l.mark][1]}`} />
              <span className="min-w-0 break-words">
                {l.text}
                {l.detail && <span className="block text-xs whitespace-pre-wrap text-dim">{l.detail}</span>}
              </span>
            </li>
          ),
        )}
      </ul>
      {(b.state === "ask" || b.state === "checking" || b.check) && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          {b.state === "ask" && (
            <>
              {button("always", "Always in this project", "bg-green font-bold text-bg")}
              {button("run", "Only now", "bg-selected hover:bg-line")}
              {button("skip", "Do not run", "bg-selected hover:bg-line")}
            </>
          )}
          {b.state === "checking" && button("stop", "Stop", "bg-selected hover:bg-line")}
          {b.check && (
            <Link href={`/codetrust?check=${b.check}`} className="text-accent hover:underline">
              See it in CodeTrust{notes.length > 0 && ` · ${notes.length} suggestion${notes.length === 1 ? "" : "s"}`}
            </Link>
          )}
        </div>
      )}
    </section>
  );
}

function Flow({ b, ask }: { b: Of<"flow">; ask: DoAsk }) {
  return (
    <section aria-label={`Flow ${b.name}`} className="rounded-box border border-line p-3">
      <h3 className="flex items-center gap-2 font-bold text-white">
        <Icon name="flow" className="text-purple" /> {b.name} <span className="font-normal text-dim">{b.reason}</span>
        <span className={`ml-auto text-xs font-normal ${b.state === "failed" ? "text-red" : b.state === "done" ? "text-green" : "text-dim"}`}>{b.state === "ask" ? "run it?" : b.state}</span>
      </h3>
      <ol className="mt-2 space-y-1">
        {b.steps.map((s, i) => (
          <li key={i}>
            <span className="flex items-start gap-2">
              <Icon name={STEP[s.status][0]} className={`mt-0.5 size-3.5 ${STEP[s.status][1]}`} />
              <span className={s.shell ? "text-text" : "italic"}>
                {s.shell && <span className="text-yellow">$ </span>}
                {s.text}
              </span>
            </span>
            {s.status === "fail" && s.output && <pre className="mt-1 ml-6 max-h-48 overflow-auto rounded bg-panel p-2 text-xs whitespace-pre-wrap text-red">{s.output}</pre>}
          </li>
        ))}
      </ol>
      {(b.state === "ask" || b.state === "failed") && (
        <div className="mt-3 flex gap-2">
          <button onClick={() => ask({ do: "action", id: `flow:run:${b.id}` })} className="rounded bg-green px-3 py-1 font-bold text-bg">
            {b.state === "failed" ? "Run again from here" : "Run"}
          </button>
          <button onClick={() => ask({ do: "action", id: `flow:skip:${b.id}` })} className="rounded bg-selected px-3 py-1 hover:bg-line">
            Skip
          </button>
        </div>
      )}
    </section>
  );
}

/** claude-haiku-5-5 → haiku-5.5, as phx shortens it. */
const shortModel = (m: string) => m.replace(/^claude-/, "").replace(/\[.*\]$/, "").replace(/-(\d+)-(\d+)$/, "-$1.$2").replace(/-\d{8}$/, "");
interface TurnProps {
  blocks: Block[];
  details: boolean;
  /** The answer still being written. */
  live: boolean;
  /** The answer to a side question. */
  aside: boolean;
  ask: DoAsk;
  onReply: (b: Block) => void;
}
type Answer = Of<"text"> | ToolBlock;

/** One answer: its text and tools in order, and what can be done with it. */
const Turn = memo(
  function Turn({ blocks, details, live, aside, ask, onReply }: TurnProps) {
    const list = blocks as Answer[];
    // Clean mode: up to the last tool call it is work; what comes after is the answer. /details shows it all.
    const work = details ? -1 : list.findLastIndex((b) => b.kind === "tool");
    const { agent, model } = list.find((b) => b.kind === "text") as Of<"text"> | undefined ?? {};
    const started = list.find((b) => b.kind === "text" && b.at) as Of<"text"> | undefined;
    const texts = blocks.filter((b): b is Of<"text"> => b.kind === "text" && !!b.text.trim());
    const said = texts.at(-1);
    const undo = blocks.filter((b): b is ToolBlock => b.kind === "tool" && !!b.undoable);
    const files = new Set(undo.map((b) => b.diff?.file ?? b.input.file_path)).size;
    return (
      <Entry
        who={`${agent ?? "✻ claude"}${model ? ` · ${shortModel(model)}` : ""}`}
        tone={agent ? "text-text" : "text-accent"}
        at={started?.at}
        aside={aside}
        end={
          !live &&
          undo.length > 0 && (
            <button onClick={() => ask({ do: "action", id: `undo:${blocks[0]!.id}` })} className="flex items-center gap-1.5 rounded px-1.5 py-0.5 text-yellow hover:bg-selected">
              <Icon name="undo" className="size-3.5" /> undo{files > 1 ? ` (${files} files)` : ""}
            </button>
          )
        }
        actions={
          !live &&
          said && (
            <>
              <CopyButton text={texts.map((b) => b.text).join("\n\n")} label="Copy the answer" />
              <ListenButton text={(list.slice(work + 1).some((b) => b.kind === "text" && b.text.trim()) ? list.slice(work + 1) : texts).flatMap((b) => (b.kind === "text" ? [b.text] : [])).join("\n\n")} />
              <button onClick={() => onReply(said)} aria-label="Reply to this answer" title="Reply" className="group rounded p-1 hover:bg-selected">
                <Icon name="reply" glow="accent" className="size-3.5" />
              </button>
            </>
          )
        }
      >
        <div className="space-y-3">
          {work >= 0 && <Folded list={list.slice(0, work + 1)} />}
          {list.length > work + 1 && <Parts list={list.slice(work + 1)} open={details} />}
        </div>
      </Entry>
    );
  },
  (a, b) => a.details === b.details && a.live === b.live && a.aside === b.aside && a.ask === b.ask && a.onReply === b.onReply && a.blocks.length === b.blocks.length && a.blocks.every((x, i) => x === b.blocks[i]),
);

/** The conversation, in order. Text and tools in a row are one answer, as phx counts them to undo. */
export function Blocks({ blocks, busy, details, notices, ask, onReply, onEdit }: { blocks: Block[]; /** Only notices, on the start screen: centered. */ notices?: boolean; busy: boolean; details: boolean; ask: DoAsk; onReply: (b: Block) => void; /** Absent: no prompt can be edited here. */ onEdit?: (b: Of<"user">) => void }) {
  // Not while something is being answered or worked on: editing restarts the session.
  const editable = busy || blocks.some((b) => b.kind === "team" && b.agents.some((a) => a.status === "running")) ? undefined : onEdit;
  const groups: (Exclude<Block, Answer> | Answer[])[] = [];
  for (const b of blocks) {
    // The agents' block stays below the answer that called them, which may go on.
    const before = groups.findLast((g) => Array.isArray(g) || g.kind !== "team");
    if (b.kind !== "text" && b.kind !== "tool") groups.push(b);
    else if (Array.isArray(before)) before.push(b);
    else groups.push([b]);
  }
  const last = groups.findLastIndex((g) => Array.isArray(g) || g.kind !== "team");
  let aside = false;
  return groups.map((g, i) => {
    if (!Array.isArray(g) && g.kind === "user") aside = !!g.aside;
    if (Array.isArray(g)) return <Turn key={g[0]!.id} blocks={g} details={details} live={busy && i === last} aside={aside} ask={ask} onReply={onReply} />;
    if (g.kind === "user") return <User key={g.id} b={g} onReply={onReply} onEdit={editable} />;
    if (g.kind === "shell") return <div key={g.id} className={WIDE}><Shell b={g} /></div>;
    if (g.kind === "flow") return <div key={g.id} className={WIDE}><Flow b={g} ask={ask} /></div>;
    if (g.kind === "delivery") return <div key={g.id} className={WIDE}><Delivery b={g} ask={ask} /></div>;
    if (g.kind === "team") return <div key={g.id} className={WIDE}><Team b={g} /></div>;
    return (
      <p key={g.id} className={`${notices ? "" : `px-1 ${WIDE}`} text-xs break-words whitespace-pre-wrap ${g.tone === "error" ? "text-red" : "text-dim"}`}>
        {g.tone === "error" ? "✗ " : "· "}
        {g.text}
      </p>
    );
  });
}
