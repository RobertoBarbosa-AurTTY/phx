import { messageOf, newProject } from "@/lib/api";
import { Link, push } from "@/lib/router";
import { useEffect, useMemo, useRef, useState } from "react";
import { type Card, DOCS, type Doc, EMPTY, FILES, GENERATED, type Kind, type Place, addCard, progress, questions, remove } from "@/lib/architecture";
import { DRAFT } from "@/lib/draft";
import { Icon } from "../icons";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { Canvas, FLOAT } from "./canvas";
import { Documents, type Opened } from "./documents";
import { Parts } from "./parts";
import { ProjectPanel, ScreensPart, SpecPanel } from "./spec";
import { useDocs } from "./use-docs";
import { useDrawing } from "./use-drawing";
import { useProject } from "./use-project";

const MAIN = "rounded-lg bg-accent px-3 py-2 text-center font-bold text-bg disabled:opacity-40";
const QUIET = "rounded-lg border border-line px-3 py-2 text-center hover:bg-selected disabled:opacity-40";
const BOX = "w-full resize-none rounded-xl border border-line bg-panel px-3 py-2 outline-none placeholder:text-dim focus:border-accent disabled:opacity-40";
/** The panel on the right and the space around it, in pixels. */
const PANEL = 380;
const inText = (e: KeyboardEvent) => e.target instanceof Element && !!e.target.closest("input, textarea, select, [contenteditable=true]");

/** The architecture of the tab's folder: a request makes the first drawing, and the user changes it part by part. */
export function ArchitecturePage() {
  const { state, down, ask } = useEngine();
  const tab = state?.tab;
  const { data, error, load, save } = useProject(tab?.cwd, tab?.busy);
  const { doc, problems, unsaved, outdated, adopt, update, flush, undo, redo } = useDrawing(data, save, load);
  const docs = useDocs(data, save, load);
  const [reading, setReading] = useState<Opened>();
  const [picked, setPicked] = useState<string>();
  /** The panel of the project, when no part is picked. */
  const [project, setProject] = useState(false);
  const [adding, setAdding] = useState(false);
  const [notice, setNotice] = useState("");
  const middle = useRef(() => ({ x: 0, y: 0 }));
  const open = useMemo(() => (doc ? questions(doc) : []), [doc]);
  const { left, done, total } = useMemo(() => (doc ? progress(doc) : { left: new Map<string, number>(), done: 0, total: 0 }), [doc]);
  const of = doc && [...doc.cards, ...doc.places].find((x) => x.id === picked);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && reading) setReading(undefined);
      else if (e.key === "Escape" && adding) setAdding(false);
      else if (e.key === "Escape" && of) setPicked(undefined);
      else if (e.key === "Escape" && project) setProject(false);
      else if (inText(e) || reading) return;
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") (e.shiftKey ? redo : undo)?.();
      else if (e.key === "Delete" && of && doc) {
        update(remove(doc, of.id));
        setPicked(undefined);
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [doc, of, project, adding, reading, undo, redo, update]);

  /** Sends a request to the tab's agent, now. */
  const send = async (request: string) => {
    if (!tab || !data) return false;
    if (tab.mode === "chat") return void setNotice("This tab is in chat mode, which writes no files. Change it to agent mode in the chat.");
    if (!(await flush()) || !(await docs.flush())) return false;
    const problem = await ask({ do: "submit", tab: tab.id, text: `${request}\n\n(Follow ${data.tools}/guide.md. Project: ${data.dir})` });
    setNotice(problem ?? "");
    return !problem;
  };
  /** Leaves the request written in the chat box, for the user to finish. */
  const toChat = async (part?: Card) => {
    if (!doc || !data) return;
    // Written again, so that the text the agent reads is the one of this drawing even when an agent made the file.
    if (!(await flush(doc)) || !(await docs.flush())) return;
    sessionStorage.setItem(DRAFT, `Build ${part ? `the part "${part.name}" of this project` : "this project"} following docs/${GENERATED}. First ask me about what is left to decide${part ? " in this part" : ""}, then show me a short plan and wait for my ok before writing code.`);
    push("/");
  };
  /** The agent writes a document with the user, in the chat. */
  const askFor = async (what: Doc, part?: Card | Place) => {
    const where = part ? `the field "${what.part}" of "${part.id}" in docs/${FILES.architecture}` : what.path;
    if (await send(`Write the ${what.label} of ${part ? `the part "${part.name}" of this project` : "this project"} with me: ${what.about}. It goes in ${where}. Keep what I already wrote there. First ask me what you need to know, and do not invent my rules.`)) push("/");
  };
  /** Makes the folder of a new project and opens it in a tab of the chat. */
  const start = async (name: string) => {
    try {
      const dir = await newProject(name);
      setNotice((await ask({ do: "action", id: "newtab" })) ?? (await ask({ do: "answer", text: dir })) ?? "");
    } catch (e) {
      setNotice(messageOf(e));
    }
  };
  const add = (kind: Kind, made?: string) => {
    if (!doc) return;
    const at = middle.current();
    const added = addCard(doc, kind, at.x, at.y, made);
    update(added.doc);
    setPicked(added.id);
    setAdding(false);
  };

  const panel = !!of || project;
  const alert = down || (outdated ? "The architecture changed in the project while you were editing." : unsaved || error || notice);
  return (
    <PageFrame
      current="/architecture"
      tools={
        data && !data.home && (
          <>
            {DOCS.map((d) => (
              <button key={d.name} onClick={() => setReading(reading?.doc === d.name && !reading.of ? undefined : { doc: d.name })} aria-pressed={reading?.doc === d.name} title={`${d.path}: ${d.about}`} className="flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-dim hover:bg-selected hover:text-white aria-pressed:bg-selected aria-pressed:text-white">
                <Icon name="file" className="size-3.5" /> {d.label}
                {docs.text(d.name).trim() && <span aria-label="written" className="size-1.5 rounded-full bg-green" />}
              </button>
            ))}
            {doc && <button onClick={() => void toChat()} disabled={!doc.cards.length} title="Leaves the request written in the chat" className="rounded-lg bg-accent px-3.5 py-1 font-bold whitespace-nowrap text-bg disabled:opacity-40">
            Send to chat
          </button>}
          </>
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
        <Canvas key={data.cwd} doc={doc} selected={picked} left={left} covered={panel ? PANEL : 0} onSelect={setPicked} onChange={update} middle={middle}>
          {(zoom) => (
            <>
              <button onClick={() => (setPicked(undefined), setProject((on) => !!of || !on))} aria-expanded={project && !of} className={`${FLOAT} absolute top-5 left-5 flex items-center gap-4 px-4 py-3 text-left hover:border-accent`} style={{ maxWidth: `calc(100% - ${panel ? PANEL + 40 : 40}px)` }}>
                <span className="min-w-0">
                  <b className="block truncate text-white">{doc.name}</b>
                  {doc.summary && <span className="block max-w-80 truncate text-xs text-dim">{doc.summary}</span>}
                </span>
                {total > 0 && (
                  <span className="shrink-0 border-l border-line pl-4 text-xs">
                    <b className="text-white">
                      {done} of {total}
                    </b>{" "}
                    <span className="text-dim">decided</span>
                    <span className="mt-1.5 block h-1 w-32 overflow-hidden rounded-full bg-line">
                      <span className="block h-full rounded-full bg-green" style={{ width: `${(done / total) * 100}%` }} />
                    </span>
                  </span>
                )}
                {done < total && (
                  <span className="flex shrink-0 items-center gap-1 text-xs text-yellow max-xl:hidden">
                    see what is left <Icon name="next" className="size-3.5" />
                  </span>
                )}
              </button>

              {panel && (
                <aside aria-label="Details" className={`${FLOAT} absolute top-5 right-5 flex max-h-[calc(100%-2.5rem)] w-[22.5rem] flex-col overflow-hidden`}>
                  {of ? (
                    <SpecPanel key={of.id} doc={doc} of={of} onChange={update} onSelect={setPicked} onRead={(d) => setReading({ doc: d, of: of.id })} onSend={() => void toChat(of as Card)} screens={"kind" in of && of.kind === "web" && <ScreensPart there={!!data.files.screens.text} busy={!!tab?.busy} onAsk={() => void send(`Draw the screens of the web app "${of.name}" of this project in docs/${FILES.screens}.`)} />} />
                  ) : (
                    <ProjectPanel doc={doc} open={open} left={total - done} onChange={update} onSelect={setPicked} onClose={() => setProject(false)} />
                  )}
                </aside>
              )}

              {adding && <div className="absolute inset-0" onClick={() => setAdding(false)} />}
              <div className="pointer-events-none absolute bottom-5 left-5 flex justify-center" style={{ right: panel ? PANEL + 20 : 20 }}>
                <div className="pointer-events-auto relative w-full max-w-[54rem]">
                  {adding && <Parts onAdd={add} />}
                  <div className={`${FLOAT} flex items-center gap-2 p-2`}>
                    <button onClick={() => setAdding((on) => !on)} aria-expanded={adding} className="flex shrink-0 items-center gap-2 rounded-xl bg-selected px-4 py-2 font-semibold text-white hover:bg-line">
                      <Icon name="plus" /> Add part
                    </button>
                    <Request busy={!!tab?.busy} onSend={(text) => send(`In the architecture of this project, change this: ${text}`)} />
                    {([["undo", undo], ["redo", redo]] as const).map(([name, go]) => (
                      <button key={name} onClick={go} disabled={!go} aria-label={name} title={name === "undo" ? "Undo (Ctrl Z)" : "Redo (Ctrl Shift Z)"} className="shrink-0 rounded-lg p-2 text-dim hover:bg-selected hover:text-white disabled:opacity-35">
                        <Icon name={name} />
                      </button>
                    ))}
                    {zoom}
                  </div>
                </div>
              </div>
            </>
          )}
        </Canvas>
      )}
      {data && !data.home && reading && <Documents opened={reading} onOpen={setReading} architecture={doc} onChange={update} docs={docs} busy={!!tab?.busy} onAsk={(d, part) => void askFor(d, part)} />}
    </PageFrame>
  );
}

function Request({ busy, onSend }: { busy: boolean; onSend: (text: string) => Promise<boolean | void> }) {
  const [text, setText] = useState("");
  const send = async () => {
    if (text.trim() && !busy && (await onSend(text.trim()))) setText("");
  };
  return (
    <label className="flex min-w-0 flex-1 items-center gap-2.5 px-2">
      <Icon name="sparkles" className="text-accent" />
      <input value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && void send()} disabled={busy} aria-label="Ask the AI for a change" placeholder="ask the AI for a change: “add a queue for the reminders”" className="min-w-0 flex-1 bg-transparent py-2 text-ellipsis outline-none placeholder:text-dim disabled:opacity-40" />
    </label>
  );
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
