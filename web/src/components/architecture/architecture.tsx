"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useMemo, useRef, useState } from "react";
import { type Card, EMPTY, FILES, GENERATED, GROUPS, KINDS, type Kind, addCard, questions, remove } from "@/lib/architecture";
import { DRAFT } from "@/lib/draft";
import { Icon } from "../icons";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { Canvas, KIND_ICON } from "./canvas";
import { ProjectPanel, ScreensPart, SpecPanel } from "./spec";
import { useDrawing } from "./use-drawing";
import { useProject } from "./use-project";

const MAIN = "rounded bg-accent px-3 py-2 text-center font-bold text-bg disabled:opacity-40";
const QUIET = "rounded border border-line px-3 py-2 text-center hover:bg-selected disabled:opacity-40";
const BOX = "w-full resize-none rounded border border-line bg-panel px-3 py-2 outline-none placeholder:text-dim focus:border-accent disabled:opacity-40";
const inText = (e: KeyboardEvent) => e.target instanceof Element && !!e.target.closest("input, textarea, select, [contenteditable=true]");

/** The architecture of the tab's folder: a request makes the first drawing, and the user changes it part by part. */
export function ArchitecturePage() {
  const router = useRouter();
  const { state, down, ask } = useEngine();
  const tab = state?.tab;
  const { data, error, load, save } = useProject(tab?.cwd, tab?.busy);
  const { doc, problems, unsaved, outdated, adopt, update, flush, undo, redo } = useDrawing(data, save, load);
  const [picked, setPicked] = useState<string>();
  const [notice, setNotice] = useState("");
  const middle = useRef(() => ({ x: 0, y: 0 }));
  const open = useMemo(() => (doc ? questions(doc) : []), [doc]);
  const about = useMemo(() => new Set(open.map((q) => q.about)), [open]);
  const of = doc && [...doc.cards, ...doc.places].find((x) => x.id === picked);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && of) setPicked(undefined);
      else if (inText(e)) return;
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") (e.shiftKey ? redo : undo)?.();
      else if (e.key === "Delete" && of && doc) {
        update(remove(doc, of.id));
        setPicked(undefined);
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [doc, of, undo, redo, update]);

  /** Sends a request to the tab's agent, now. */
  const send = async (request: string) => {
    if (!tab || !data) return false;
    if (tab.mode === "chat") return void setNotice("This tab is in chat mode, which writes no files. Change it to agent mode in the chat.");
    if (!(await flush())) return false;
    const problem = await ask({ do: "submit", tab: tab.id, text: `${request}\n\n(Follow ${data.tools}/guide.md. Project: ${data.dir})` });
    setNotice(problem ?? "");
    return !problem;
  };
  /** Leaves the request written in the chat box, for the user to finish. */
  const toChat = async (part?: Card) => {
    if (!doc || !data) return;
    // Written again, so that the text the agent reads is the one of this drawing even when an agent made the file.
    if (!(await flush(doc))) return;
    sessionStorage.setItem(DRAFT, `Build ${part ? `the part "${part.name}" of this project` : "this project"} following docs/${GENERATED}. First ask me about what is left to decide${part ? " in this part" : ""}, then show me a short plan and wait for my ok before writing code.`);
    router.push("/");
  };
  /** Makes the folder of a new project and opens it in a tab of the chat. */
  const start = async (name: string) => {
    try {
      const res = await fetch("/api/architecture", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name }) });
      const body = await res.json();
      if (!res.ok) return setNotice(body.error);
      setNotice((await ask({ do: "action", id: "newtab" })) ?? (await ask({ do: "answer", text: body.dir })) ?? "");
    } catch {
      setNotice("The phx-web server did not answer.");
    }
  };
  const add = (kind: Kind) => {
    if (!doc) return;
    const at = middle.current();
    const made = addCard(doc, kind, at.x, at.y);
    update(made.doc);
    setPicked(made.id);
  };

  const alert = down || (outdated ? "The architecture changed in the project while you were editing." : unsaved || error || notice);
  return (
    <PageFrame
      current="/architecture"
      tools={
        doc && (
          <button onClick={() => void toChat()} disabled={!doc.cards.length} title="Leaves the request written in the chat" className="rounded bg-accent px-3 py-1 font-bold whitespace-nowrap text-bg disabled:opacity-40">
            Send to chat
          </button>
        )
      }
    >
      {alert && (
        <p role="alert" className="flex gap-3 border-b border-line px-4 py-1.5 text-red">
          {alert}
          {outdated && (
            <button className="text-accent underline" onClick={adopt}>
              open the new version
            </button>
          )}
        </p>
      )}
      {tab?.busy && (
        <p role="status" className="flex gap-3 border-b border-line px-4 py-1.5 text-dim">
          <span className={tab.permission ? "text-accent" : ""}>{tab.permission ? "The agent asked for a permission." : "The agent is working in this folder…"}</span>
          <Link href="/" className="text-accent underline">
            see it in the chat
          </Link>
        </p>
      )}
      {!data ? (
        <p role="status" className="m-auto text-dim">
          opening the project…
        </p>
      ) : data.home ? (
        <NewProject onStart={start} />
      ) : !doc ? (
        <Start folder={data.cwd} busy={!!tab?.busy} broken={problems} onSend={(text) => send(`Draw the architecture of this project: ${text}`)} onCode={() => send("Read the code of this project and draw the architecture it has today.")} onFix={() => send(`Fix docs/${FILES.architecture} until the checker says that all is ok.`)} onEmpty={() => update({ ...EMPTY, name: data.dir.split("/").at(-1) || EMPTY.name })} />
      ) : (
        <div className="flex min-h-0 flex-1">
          <nav aria-label="Parts" className="flex w-48 shrink-0 flex-col overflow-y-auto border-r border-line bg-panel">
            <div className="sticky top-0 z-10 flex gap-1.5 border-b border-line bg-panel p-3">
              {([["undo", undo], ["redo", redo]] as const).map(([name, go]) => (
                <button key={name} onClick={go} disabled={!go} aria-label={name} title={name === "undo" ? "Undo (Ctrl Z)" : "Redo (Ctrl Shift Z)"} className="flex-1 rounded border border-line py-1.5 hover:bg-selected disabled:opacity-40">
                  <Icon name={name} className="mx-auto size-4" />
                </button>
              ))}
            </div>
            <div className="flex flex-col gap-3 p-3">
              {GROUPS.map((group) => (
                <section key={group.label} className="flex flex-col gap-1">
                  <h2 className="px-0.5 pb-0.5 text-[0.65rem] font-bold tracking-wide text-dim uppercase">{group.label}</h2>
                  {group.kinds.map((kind) => (
                    <button key={kind} onClick={() => add(kind)} title={`Add ${KINDS[kind].label}`} className="group flex items-center gap-2.5 rounded-md border border-transparent px-2 py-1.5 text-left text-sm hover:border-line hover:bg-selected hover:text-white">
                      <span className="flex size-6 shrink-0 items-center justify-center rounded bg-raised text-dim group-hover:text-accent">
                        <Icon name={KIND_ICON[kind]} className="size-4" />
                      </span>
                      {KINDS[kind].label}
                    </button>
                  ))}
                </section>
              ))}
            </div>
          </nav>
          <div className="flex min-w-0 flex-1 flex-col">
            <Canvas key={data.cwd} doc={doc} selected={picked} open={about} onSelect={setPicked} onChange={update} middle={middle} />
            <div className="border-t border-line p-3">
              <Request busy={!!tab?.busy} onSend={(text) => send(`In the architecture of this project, change this: ${text}`)} />
            </div>
          </div>
          <aside aria-label="Details" className="flex w-[27rem] shrink-0 flex-col border-l border-line bg-panel">
            {of ? (
              <>
                <button onClick={() => setPicked(undefined)} className="flex items-center gap-1.5 border-b border-line px-5 py-2 text-left text-xs text-dim hover:text-white">
                  <Icon name="back" className="size-3.5" /> project · {open.length} to decide
                </button>
                <SpecPanel key={of.id} doc={doc} of={of} onChange={update} onSelect={setPicked} onSend={() => void toChat(of as Card)} screens={"kind" in of && of.kind === "web" && <ScreensPart there={!!data.files.screens.text} busy={!!tab?.busy} onAsk={() => void send(`Draw the screens of the web app "${of.name}" of this project in docs/${FILES.screens}.`)} />} />
              </>
            ) : (
              <ProjectPanel doc={doc} open={open} onChange={update} onSelect={setPicked} />
            )}
          </aside>
        </div>
      )}
    </PageFrame>
  );
}

function Request({ busy, onSend }: { busy: boolean; onSend: (text: string) => Promise<boolean | void> }) {
  const [text, setText] = useState("");
  const send = async () => {
    if (text.trim() && !busy && (await onSend(text.trim()))) setText("");
  };
  return <input value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && void send()} disabled={busy} aria-label="Ask the AI for a change" placeholder="ask the AI for a change: “add a queue for the reminders”" className={BOX} />;
}

/** The tab is on the user's home: a project needs a folder of its own. */
function NewProject({ onStart }: { onStart: (name: string) => void }) {
  const [name, setName] = useState("");
  return (
    <form
      className="m-auto flex w-[min(34rem,92vw)] flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        onStart(name);
      }}
    >
      <h1 className="text-2xl font-bold text-white">Which project is it?</h1>
      <p className="text-dim">The chat tab is on your home folder. Give the project a name, and it gets a folder in ~/projetos. For a project that already exists, open its folder in a chat tab.</p>
      <input autoFocus value={name} onChange={(e) => setName(e.target.value)} aria-label="Name of the project" placeholder="project-name" className={BOX} />
      <button className={MAIN} disabled={!name.trim()}>
        Continue
      </button>
    </form>
  );
}

interface StartProps {
  folder: string;
  busy: boolean;
  broken: string[];
  onSend: (text: string) => void;
  onCode: () => void;
  onFix: () => void;
  onEmpty: () => void;
}
function Start({ folder, busy, broken, onSend, onCode, onFix, onEmpty }: StartProps) {
  const [text, setText] = useState("");
  return (
    <div className="m-auto flex w-[min(42rem,92vw)] flex-col gap-3">
      <p className="text-xs text-blue">{folder}</p>
      <h1 className="text-2xl font-bold text-white">What do you want to build?</h1>
      <textarea autoFocus rows={5} value={text} onChange={(e) => setText(e.target.value)} aria-label="What you want to build" placeholder="Describe what you want to build: the idea, language, database, tests and how it runs." className={BOX} />
      <div className="flex gap-2">
        <button className={`${MAIN} flex-1`} disabled={busy || !text.trim()} onClick={() => onSend(text.trim())}>
          Draw it
        </button>
        <button className={QUIET} disabled={busy || broken.length > 0} onClick={onEmpty}>
          Start empty
        </button>
        <button className={QUIET} disabled={busy} onClick={onCode}>
          Read my code
        </button>
      </div>
      <p className="text-xs text-dim">The AI makes the first drawing in docs/{FILES.architecture}. What you did not say comes marked as its suggestion, and you change whatever you want.</p>
      {broken.length > 0 && !busy && (
        <div className="flex items-center gap-3 text-red">
          <span title={broken.join("\n")}>docs/{FILES.architecture} could not be read: {broken[0]}</span>
          <button className={QUIET} onClick={onFix}>
            Ask to fix it
          </button>
        </div>
      )}
    </div>
  );
}
