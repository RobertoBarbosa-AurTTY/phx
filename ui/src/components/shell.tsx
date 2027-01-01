import { agentsAtWork } from "@/lib/team";
import { bookHref } from "@/lib/library";
import * as api from "@/lib/api";
import { push } from "@/lib/router";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Agent, DEFAULT_AGENT } from "@/lib/agents";
import { COMMAND_PAGES } from "@/lib/commands";
import type { Conversation } from "@/lib/conversations";
import type { Ask, Block } from "@/lib/engine";
import { referencesIn } from "@/lib/reference";
import { DRAFT } from "@/lib/draft";
import { TeamBar } from "./chat/team";
import { AgentsPanel } from "./agents-panel";
import { Blocks } from "./chat/blocks";
import { Spinner } from "./chat/spinner";
import { LogsPanel } from "./chat/logs-panel";
import { OverlayPanel } from "./chat/overlay";
import { Permission } from "./chat/permission";
import { Composer, type Draft, EMPTY } from "./composer";
import { HistoryPanel, type HistoryState } from "./history-panel";
import { Icon } from "./icons";
import { Sidebar } from "./sidebar";
import { StatusBar } from "./status-bar";
import { TopBar } from "./top-bar";
import { UsagePanel, type UsageState } from "./usage-panel";
import { useEngine } from "./use-engine";
import { useVoice } from "./voice/use-voice";
import { VoicePanel } from "./voice/voice-panel";
import { Wordmark } from "./wordmark";

/** The mascot's bubbles: top (%), size (px), seconds to cross, and a negative delay so they start spread out. */
const BUBBLES = [[18, 5, 5.2, -1], [38, 8, 6.8, -4.5], [58, 4, 4.4, -2.6], [76, 7, 6.1, -0.4], [92, 5, 5.6, -3.7]] as const;

const dialog = "m-auto max-h-[90dvh] w-[min(52rem,94vw)] overflow-y-auto rounded-lg border border-accent bg-panel text-text outline-none shadow-2xl shadow-black backdrop:bg-black/60";
const outside = (e: React.MouseEvent<HTMLDialogElement>) => e.target === e.currentTarget && e.currentTarget.close();

/** How long the second Esc has to stop the answer, in ms. */
const ESC_AGAIN = 3000;
const STOP_HINT = "Press Esc again to stop the answer.";

export function Shell() {
  const { state, down, ask: request } = useEngine();
  const { app, tab, overlay = null } = state ?? {};
  const blocks = state?.blocks ?? [];
  /** What is being written, in each tab. */
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  const written = drafts[tab?.id ?? ""] ?? EMPTY;
  // An aside is Claude's session file put back afterwards; Grok keeps its session on its side.
  const noAside = tab && /^grok/.test(tab.model) ? "Side questions need a Claude session: this tab is on Grok" : undefined;
  const asked = noAside && written.aside ? { ...written, aside: false } : written;
  // The message being edited may have left the screen (another conversation): then it is just a new one.
  const draft = asked.editing && !blocks.some((b) => b.id === asked.editing?.id) ? { ...asked, editing: undefined } : asked;
  const setDraft = useCallback((id: string, next: Draft) => setDrafts((all) => ({ ...all, [id]: next })), []);
  // What another page left to be asked: it waits in the box, sent only by the user.
  useEffect(() => {
    const text = tab && sessionStorage.getItem(DRAFT);
    if (!text) return;
    sessionStorage.removeItem(DRAFT);
    setDraft(tab.id, { ...EMPTY, text });
  }, [tab, setDraft]);
  // undefined = what the window has room for: open on a desktop, closed on a phone.
  const [sidebar, setSidebar] = useState<boolean>();
  const [notice, setNotice] = useState("");
  const [updating, setUpdating] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  /** The message box stays out of the voice mode until the keyboard button asks for it. */
  const [typing, setTyping] = useState(false);
  const voiceOpen = useRef(false);
  const help = useRef<HTMLDialogElement>(null);
  const usagePanel = useRef<HTMLDialogElement>(null);
  const agentsPanel = useRef<HTMLDialogElement>(null);
  const overlayPanel = useRef<HTMLDialogElement>(null);
  const historyPanel = useRef<HTMLDialogElement>(null);
  const [agents, setAgents] = useState<{ list?: Agent[]; error?: string }>({});
  /** Counts the times the panel opened: each one starts at the agent in use. */
  const [agentsOpen, setAgentsOpen] = useState(0);
  const [day, setDay] = useState<HistoryState>({ status: "loading" });
  const [historyOpen, setHistoryOpen] = useState(0);
  const [usage, setUsage] = useState<UsageState>({ status: "loading" });
  const [ticket, setTicket] = useState<number>();
  const [saved, setSaved] = useState<{ conversations?: Conversation[]; error?: string }>({});
  /** Only one panel is open at a time. */
  const closePanels = () => [help, usagePanel, agentsPanel, historyPanel, overlayPanel].forEach((p) => p.current?.close());

  /** Asks phx for something; what goes wrong shows above the message box. */
  const ask = useCallback((what: Ask) => void request(what).then((problem) => problem && setNotice(problem)), [request]);
  const toggleSidebar = () => setSidebar((open) => !(open ?? window.matchMedia("(min-width: 48rem)").matches));

  // ---- phx's boxes: phx says which one is open
  const kind = overlay?.kind;
  const boxOpen = useRef(false);
  // On every change of the box, not only of its kind: one may close and another of the same kind open in the same patch.
  useEffect(() => {
    const [mine, others] = kind === "agents" ? [agentsPanel, overlayPanel] : [overlayPanel, agentsPanel];
    others.current?.close();
    if (!kind) {
      mine.current?.close();
      if (boxOpen.current) input.current?.focus();
      boxOpen.current = false;
      return;
    }
    boxOpen.current = true;
    for (const p of [help, usagePanel, historyPanel]) p.current?.close();
    if (mine.current?.open) return;
    mine.current?.showModal();
    if (kind === "agents") {
      setAgentsOpen((n) => n + 1);
      void loadAgents();
    }
  }, [overlay, kind]);
  const openKind = useRef(kind);
  openKind.current = kind;
  /** Closed here (Esc, a click outside, the button): phx closes it too, unless it already moved to another box. */
  const closed = (mine: (k: string) => boolean) => () => {
    if (openKind.current && mine(openKind.current)) ask({ do: "close" });
  };

  /** Read again each time it opens; what was there stays on screen meanwhile. */
  const loadUsage = async () => {
    setUsage((old) => (old.status === "ready" ? old : { status: "loading" }));
    try {
      setUsage({ status: "ready", usage: await api.usage() });
    } catch (e) {
      setUsage({ status: "error", message: api.messageOf(e) });
    }
  };
  const loadDay = async () => {
    setDay((old) => (old.status === "ready" ? old : { status: "loading" }));
    try {
      setDay({ status: "ready", history: await api.today() });
    } catch (e) {
      setDay({ status: "error", message: api.messageOf(e) });
    }
  };
  /** Read again each time it opens: the files are edited outside. */
  const loadAgents = async () => {
    try {
      setAgents({ list: [DEFAULT_AGENT, ...(await api.agents())] });
    } catch (e) {
      setAgents({ error: api.messageOf(e) });
    }
  };
  const loadHistory = useCallback(async () => {
    try {
      setSaved({ conversations: await api.conversations() });
    } catch (e) {
      setSaved({ error: api.messageOf(e) });
    }
  }, []);
  // The list follows the tab, and is read again when an answer ends.
  const ready = !!tab;
  useEffect(() => {
    if (ready) void loadHistory();
  }, [ready, tab?.cwd, tab?.sessionId, tab?.busy, loadHistory]);
  // Conversations also change in the terminal: read them again when the user comes back to this window.
  useEffect(() => {
    window.addEventListener("focus", loadHistory);
    return () => window.removeEventListener("focus", loadHistory);
  }, [loadHistory]);

  const toggleHistory = () => {
    if (historyPanel.current?.open) return historyPanel.current.close();
    closePanels();
    setHistoryOpen((n) => n + 1);
    historyPanel.current?.showModal();
    void loadDay();
  };
  const toggleUsage = () => {
    if (usagePanel.current?.open) return usagePanel.current.close();
    closePanels();
    usagePanel.current?.showModal();
    // The panel itself takes the focus: the arrows scroll it, and no button looks chosen.
    usagePanel.current?.focus();
    void loadUsage();
  };
  const openHelp = () => {
    closePanels();
    help.current?.showModal();
  };
  const palette = () => {
    closePanels();
    if (tab) setDraft(tab.id, { ...draft, text: "/" });
    input.current?.focus();
  };
  const openTickets = (id?: number) => {
    setTicket(id);
    ask({ do: "action", id: "tickets" });
  };
  const reply = useCallback(
    (b: Block) => {
      if (!tab || (b.kind !== "user" && b.kind !== "text")) return;
      const quote = { id: b.id, excerpt: b.text.replace(/\s+/g, " ").slice(0, 200) || "picture" };
      setDrafts((all) => ({ ...all, [tab.id]: { ...(all[tab.id] ?? EMPTY), reply: quote } }));
      input.current?.focus();
    },
    [tab?.id],
  );

  const edit = useCallback(
    (b: Extract<Block, { kind: "user" }>) => {
      if (!tab) return;
      setDraft(tab.id, { ...EMPTY, text: b.text, editing: { id: b.id, pictures: !!b.images?.length } });
      input.current?.focus();
    },
    [tab?.id, setDraft],
  );
  /** A queued message goes back to the box, after what is already written there. */
  const takeBack = (index: number, queued: { text: string; aside: boolean }) => {
    if (!tab) return;
    ask({ do: "unqueue", tab: tab.id, index });
    setDraft(tab.id, { ...draft, text: [draft.text, queued.text].filter(Boolean).join("\n"), aside: queued.aside });
    input.current?.focus();
  };

  // ---- the conversation follows the end, unless the user scrolled up to read
  const chat = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const [away, setAway] = useState(false);
  const toEnd = () => {
    follow.current = true;
    setAway(false);
    chat.current?.scrollTo({ top: chat.current.scrollHeight });
  };
  useLayoutEffect(() => {
    if (follow.current && chat.current) chat.current.scrollTop = chat.current.scrollHeight;
  }, [state?.blocks, tab?.thinking, tab?.permission, !!state?.logs]);
  useLayoutEffect(toEnd, [tab?.id, tab?.sessionId]);

  // Another conversation in the tab starts in context, as in phx. The id that arrives with the first answer is not another one.
  const talk = useRef({ tab: tab?.id, session: tab?.sessionId });
  useEffect(() => {
    const before = talk.current;
    talk.current = { tab: tab?.id, session: tab?.sessionId };
    if (!tab || tab.busy || before.tab !== tab.id || before.session === tab.sessionId) return;
    setDrafts((all) => (all[tab.id]?.aside ? { ...all, [tab.id]: { ...all[tab.id]!, aside: false } } : all));
  }, [tab?.id, tab?.sessionId, tab?.busy]);

  const installUpdate = async () => {
    setUpdating(true);
    setNotice("Looking for a new version…");
    setNotice(await api.update().catch(api.messageOf));
    setUpdating(false);
  };
  /** From the bar: phx starts again, and what is being written would be lost. */
  const updateFromBar = () => {
    if (Object.values(drafts).some((d) => d.text.trim() || d.images.length)) return setNotice("Send or clear the message you are writing before updating: phx starts again.");
    void installUpdate();
  };

  const send = async (other?: string) => {
    if (!tab) return;
    const text = (other ?? draft.text).trim();
    if (!text && !draft.images.length) return;
    const [, name = "", arg = ""] = /^\/(\S+)\s*([\s\S]*)$/.exec(text) ?? [];
    setNotice("");
    if (draft.editing && tab.busy) return setNotice("Stop the answer (or wait) before sending an edited message.");
    const id = tab.id;
    // context / aside stays as it was chosen.
    const blank: Draft = { ...EMPTY, aside: draft.aside };
    if (name === "help") {
      setDraft(id, blank);
      return openHelp();
    }
    if (name === "update") {
      setDraft(id, blank);
      return installUpdate();
    }
    // The same as in phx: /library, /library ddia, /library ddia 42. "/learning mark …" is phx's.
    if (COMMAND_PAGES[name] && !arg.startsWith("mark")) {
      setDraft(id, blank);
      const [, book, page] = /^(.*?)(?:\s+(?:p\.?\s*)?(\d+))?$/.exec(name === "library" ? arg.trim() : "") ?? [];
      return push(book ? bookHref(book, page) : COMMAND_PAGES[name]);
    }
    const isMessage = !/^[/!]/.test(text);
    // A command leaves the pictures and the quote for the message.
    setDraft(id, isMessage ? blank : { ...draft, text: "" });
    follow.current = true;
    const problem = await request({ do: "submit", tab: id, text, ...(isMessage && { images: draft.images, replyTo: draft.reply?.id, aside: draft.aside, editOf: draft.editing?.id }) });
    if (!problem) {
      if (voiceOpen.current) setTyping(false);
      return;
    }
    setNotice(problem);
    // Nothing written is lost.
    setDrafts((all) => (all[id]?.text ? all : { ...all, [id]: draft }));
  };

  // ---- the voice mode: what is said goes out as a message, and the answer is read back
  const voice = useVoice({
    tab: tab?.id,
    busy: !!tab?.busy,
    blocks,
    asking: !!tab?.permission && !tab.permission.judging,
    tasks: tab?.tasks ?? [],
    send: async (text) => {
      if (!tab) return "O phx ainda não respondeu.";
      follow.current = true;
      return request({ do: "submit", tab: tab.id, text });
    },
  });
  const voiceOn = voice.state !== "off";
  voiceOpen.current = voiceOn;
  const toggleVoice = () => {
    // Out of the message box, so that space speaks.
    if (!voiceOn) input.current?.blur();
    setTyping(false);
    voice.toggle();
  };
  useEffect(() => {
    if (voiceOn && typing) input.current?.focus();
  }, [voiceOn, typing]);

  const escAt = useRef({ tab: "", at: 0 });
  const keys = useRef<(e: KeyboardEvent) => void>(() => {});
  keys.current = (e) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const free = !document.querySelector("dialog[open]") && !document.querySelector("[role=menu]");
    const inControl = e.target instanceof Element && !!e.target.closest("input, textarea, select, button, a, [contenteditable]");
    if (voiceOn && free && e.key === "Escape") {
      if (typing) setTyping(false);
      else voice.close();
    }
    else if (voiceOn && free && e.code === "Space" && !inControl && !ctrl && !e.altKey) {
      if (!e.repeat) voice.talk();
    } else if (voiceOn && free && !inControl && !ctrl && !e.altKey && e.key.toLowerCase() === "m") {
      if (!e.repeat) voice.mute();
    } else if (e.key === "F1") openHelp();
    else if (ctrl && e.key.toLowerCase() === "d") toggleUsage();
    else if (e.ctrlKey && e.key.toLowerCase() === "h") toggleHistory();
    else if (ctrl && e.key.toLowerCase() === "k") palette();
    else if (ctrl && e.key.toLowerCase() === "b") toggleSidebar();
    else if (e.altKey && !ctrl && /^[1-9]$/.test(e.key)) ask({ do: "action", id: `tab:${Number(e.key) - 1}` });
    else {
      if (e.key === "Escape" && !document.querySelector("dialog[open]") && !document.querySelector("[role=menu]")) {
        const working = tab && (tab.busy || agentsAtWork(state?.blocks ?? []));
        // The first Esc only asks: one pressed by accident must not cost the answer. A key held down is one press.
        if (working && e.repeat) return;
        const again = working && escAt.current.tab === tab.id && Date.now() - escAt.current.at < ESC_AGAIN;
        escAt.current = { tab: working && !again ? tab.id : "", at: Date.now() };
        setNotice(working && !again ? STOP_HINT : "");
        if (again) ask({ do: "interrupt", tab: tab.id });
        else if (working) setTimeout(() => setNotice((n) => (n === STOP_HINT ? "" : n)), ESC_AGAIN);
      }
      return;
    }
    e.preventDefault();
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const references = referencesIn(draft.text).map((id) => ({ id, title: saved.conversations?.find((c) => c.id === id)?.title }));
  const talking = blocks.some((b) => b.kind !== "notice");
  const last = blocks.findLast((b) => b.kind === "user");

  return (
    <div className="flex h-full flex-col">
      <TopBar current="/" help={help}>
        <button onClick={toggleSidebar} aria-label="Show or hide the sidebar" aria-controls="sidebar" title="Ctrl B" className="group rounded p-1.5 hover:bg-selected">
          <Icon name="sidebar" glow="accent" />
        </button>
        <button onClick={() => ask({ do: "action", id: "newtab" })} aria-label="New tab" title="New tab: another folder" className="group rounded p-1.5 hover:bg-selected">
          <Icon name="plus" glow="green" />
        </button>
      </TopBar>

      <div className="relative flex min-h-0 flex-1">
        <div className={sidebar === undefined ? "hidden md:flex" : sidebar ? "flex" : "hidden"}>
          <Sidebar tab={tab} tickets={state?.tickets ?? []} history={{ ...saved, open: tab?.sessionId, onReload: loadHistory, onOpen: (id) => ask({ do: "open", id }), onNotice: setNotice }} onNew={() => ask({ do: "action", id: "conv:0" })} onTicket={openTickets} />
        </div>

        <main className={`relative flex min-w-0 flex-1 flex-col overflow-hidden px-4 ${voiceOn && !typing ? "" : "pb-4"}`}>
          {app && app.tabs.length > 1 && (
            <nav aria-label="Tabs" className="-mx-4 flex shrink-0 overflow-x-auto border-b border-line px-2">
              {app.tabs.map((t, i) => (
                <span key={t.id} className={`group/tab flex shrink-0 items-center border-b-2 ${i === app.active ? "border-accent text-white" : "border-transparent text-dim hover:text-text"}`}>
                  <button onClick={() => ask({ do: "action", id: `tab:${i}` })} aria-current={i === app.active || undefined} title={`${t.cwd} · Alt ${i + 1}`} className="flex items-center gap-2 py-1.5 pl-2.5">
                    <Icon name={t.busy ? "loading" : "folder"} className={`size-3.5 ${t.busy ? "animate-spin text-accent motion-reduce:animate-none" : ""}`} />
                    {t.name}
                    {(t.asking || t.unread) && <span className={`size-1.5 rounded-full ${t.asking ? "bg-yellow" : "bg-accent"}`} title={t.asking ? "waiting for you" : "new answer"} />}
                  </button>
                  <button onClick={() => ask({ do: "action", id: `tabclose:${i}` })} aria-label={`Close ${t.name}`} className="group mx-1 rounded p-1 opacity-0 group-hover/tab:opacity-100 hover:bg-selected focus-visible:opacity-100">
                    <Icon name="close" glow="red" className="size-3" />
                  </button>
                </span>
              ))}
            </nav>
          )}

          {voiceOn ? (
            <VoicePanel state={voice.state} muted={voice.muted} line={voice.line} level={voice.level} grok={!!tab && /^grok/.test(tab.model)} onMute={voice.mute} />
          ) : talking && tab && app ? (
            <div className="relative -mx-4 flex min-h-0 flex-1 flex-col">
              <div
                ref={chat}
                tabIndex={0}
                aria-label="Conversation"
                role="region"
                onScroll={(e) => {
                  const el = e.currentTarget;
                  follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
                  setAway(!follow.current);
                }}
                className="min-h-0 flex-1 overflow-y-auto px-4 outline-none"
              >
                <div className="space-y-5 py-4">
                  <Blocks blocks={blocks} busy={tab.busy} details={app.details} ask={ask} onReply={reply} onEdit={edit} />
                  {tab.busy && !tab.permission && (
                    <p role="status" className="flex items-center gap-2 px-1 text-dim">
                      <Spinner /> {tab.thinking ? "thinking…" : "working…"} <span className="text-xs">esc twice stops</span>
                    </p>
                  )}
                </div>
              </div>
              {away && (
                <button onClick={toEnd} aria-label="Go to the end" className="group absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full border border-line bg-raised p-1.5 shadow-lg shadow-black/50">
                  <Icon name="chevron" glow="accent" />
                </button>
              )}
            </div>
          ) : (
            <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
              {/* The logs take its place. */}
              {!state?.logs && (
                <div className={`lume min-w-0 ${references.length ? "w-[min(28dvh,60%)]" : "w-[min(32dvh,60%)]"}`} data-awake={draft.text.trim() !== ""}>
                  {/* Before the fish, so they pass behind it. */}
                  {BUBBLES.map(([top, width, seconds, delay]) => (
                    <span key={top} className="lume-bubble" style={{ top: `${top}%`, width, animationDuration: `${seconds}s`, animationDelay: `${delay}s` }} />
                  ))}
                  <img src="/lume.webp" alt="Lume, the anglerfish of Phoenix" className="lume-body absolute inset-0 size-full object-contain" />
                  <img src="/lume.webp" alt="" className="lume-tail absolute inset-0 size-full object-contain" />
                  <span className="lume-eye" />
                  <span className="lume-glow" />
                </div>
              )}
              <div className={`relative text-center ${state?.logs ? "" : "-mt-[3dvh]"}`}>
                <Wordmark />
                <p className="group mt-3 flex h-5 items-center justify-center gap-1.5 text-dim">
                  {tab && (
                    <>
                      <Icon name="folder" glow="blue" /> {tab.cwd}
                      {tab.branch && (
                        <>
                          <Icon name="branch" className="ml-2" /> {tab.branch}
                        </>
                      )}
                    </>
                  )}
                </p>
              </div>
              {tab && (
                <div className="relative mt-3 max-h-24 w-full overflow-y-auto text-center">
                  <Blocks blocks={blocks.slice(-4)} notices busy={false} details={false} ask={ask} onReply={reply} />
                </div>
              )}
            </div>
          )}

          {state?.logs && <LogsPanel key={state.logs.spec} logs={state.logs} lines={state.logLines} ask={ask} />}
          {tab?.permission && <Permission key={tab.permission.requestId} p={tab.permission} tab={tab.id} ask={ask} />}

          {(down || notice || !state || !voiceOn || typing) && (
            <p role="status" className={`relative mx-auto h-7 w-full shrink-0 truncate px-1 ${down ? "text-red" : "text-yellow"}`} title={down ?? notice}>
              {down ?? (state ? notice : "starting phx…")}
            </p>
          )}
          {tab && tab.queue.length > 0 && (
            <>
            {tab.held && (
              <p className="mx-auto mb-1 flex w-full items-center gap-2 px-1 text-xs text-yellow">
                You stopped it: the queue is waiting.
                <button onClick={() => ask({ do: "resume", tab: tab.id })} className="rounded bg-selected px-2 py-0.5 font-bold text-text hover:bg-line">
                  send now
                </button>
              </p>
            )}
            <ul aria-label="Queue" className={`mx-auto mb-2 max-h-28 w-full shrink-0 space-y-1 overflow-y-auto ${voiceOn && !typing ? "order-first" : ""}`}>
              {tab.queue.map((q, i) => (
                <li key={i} className="flex items-center gap-2 rounded border border-dashed border-line px-3 py-1 text-xs text-dim">
                  <span className="shrink-0 font-bold">next {i + 1}</span>
                  {q.aside && <span className="shrink-0 text-yellow">aside</span>}
                  <span className="min-w-0 truncate text-text">{q.text}</span>
                  {q.editable && (
                    <button onClick={() => takeBack(i, q)} aria-label="Edit it" title="Back to the box" className="group ml-auto rounded p-0.5 hover:bg-selected">
                      <Icon name="edit" glow="accent" className="size-3.5" />
                    </button>
                  )}
                  <button onClick={() => ask({ do: "unqueue", tab: tab.id, index: i })} aria-label="Take it out of the queue" className={`group rounded p-0.5 hover:bg-selected ${q.editable ? "" : "ml-auto"}`}>
                    <Icon name="close" glow="red" className="size-3.5" />
                  </button>
                </li>
              ))}
            </ul>
            </>
          )}
          {references.length > 0 && (
            <ul aria-label="Conversations referred to" className={`relative mx-auto mb-2 flex w-full flex-wrap gap-2 ${voiceOn && !typing ? "order-first" : ""}`}>
              {references.map((r) => (
                <li key={r.id} className={`flex max-w-full items-center gap-2 rounded border border-line bg-raised px-2 py-1 text-xs ${r.title ? "" : "text-red"}`}>
                  <Icon name="link" className="size-3.5 text-dim" />
                  <span className="truncate">{r.title ?? "conversation not found"}</span>
                </li>
              ))}
            </ul>
          )}
          {(!voiceOn || typing) && <TeamBar blocks={blocks} />}
          {(!voiceOn || typing) && (
          <Composer
            voice={{ on: voiceOn, toggle: toggleVoice }}
            draft={draft}
            onChange={(next) => {
              if (tab) setDraft(tab.id, next);
              setNotice("");
            }}
            onSend={send}
            onStop={() => tab && ask({ do: "interrupt", tab: tab.id })}
            onToggleMode={() => ask({ do: "action", id: "mode" })}
            onProblem={setNotice}
            commands={state?.commands ?? []}
            busy={!!tab?.busy}
            agents={agentsAtWork(blocks)}
            noAside={noAside}
            last={last?.kind === "user" ? last.text : undefined}
            placeholder={tab && draft.aside ? "side question · dropped when back in context" : tab ? `ask ${tab.modelLabel} something…` : "connecting to phx…"}
            inputRef={input}
          />
          )}
        </main>
      </div>

      <StatusBar app={app} tab={tab} ask={ask} updating={updating} onUpdate={updateFromBar} onHistory={toggleHistory} onUsage={toggleUsage} />

      <dialog ref={agentsPanel} aria-labelledby="agents-title" onClick={outside} onClose={closed((k) => k === "agents")} className={dialog}>
        {agentsOpen > 0 && (
          <AgentsPanel
            key={agentsOpen}
            agents={agents.list}
            error={agents.error}
            active={app?.agent.id ?? ""}
            onUse={(a) => ask({ do: "agent", id: a.id })}
            onRetry={loadAgents}
            onEdit={(i) => ask({ do: "action", id: `agentedit:${i}` })}
            onNew={() => ask({ do: "action", id: "agentnew" })}
          />
        )}
      </dialog>

      {/* A click outside does not close it: there may be something written. */}
      <dialog ref={overlayPanel} aria-label={kind} onClose={closed((k) => k !== "agents")} className={kind === "report" ? dialog.replace("52rem", "76rem") : kind === "file" ? dialog.replace("52rem", "58rem").replace("border-accent", "border-line") : dialog}>
        {overlay && app && tab && <OverlayPanel overlay={overlay} app={app} model={tab.model} tickets={state!.tickets} ticket={ticket} ask={ask} />}
      </dialog>

      <dialog ref={historyPanel} aria-labelledby="history-title" onClick={outside} className={dialog}>
        {historyOpen > 0 && <HistoryPanel key={historyOpen} state={day} onRetry={loadDay} />}
      </dialog>

      <dialog ref={usagePanel} tabIndex={-1} aria-labelledby="usage-title" onClick={outside} className={dialog.replace("52rem", "60rem")}>
        <UsagePanel state={usage} onRetry={loadUsage} />
      </dialog>
    </div>
  );
}
