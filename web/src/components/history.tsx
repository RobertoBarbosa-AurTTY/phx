"use client";

import { type KeyboardEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { changeConversation } from "@/app/actions";
import type { Conversation } from "@/lib/conversations";
import { referenceLink } from "@/lib/reference";
import { Icon } from "./icons";
import { Box, row } from "./sidebar";

export interface HistoryProps {
  /** undefined while loading. */
  conversations?: Conversation[];
  error?: string;
  onReload: () => Promise<void>;
  /** Id of the one on the screen. */
  open?: string;
  onOpen: (id: string) => void;
  onNotice: (text: string) => void;
}

const AGENTS = ["all", "claude", "deepseek", "grok"] as const;
const MARK = {
  claude: { sign: "✳", color: "text-accent", name: "Claude" },
  deepseek: { sign: "◆", color: "text-green", name: "DeepSeek" },
  grok: { sign: "⊘", color: "text-blue", name: "Grok" },
};

/** Searches the text of every conversation, a moment after the typing stops. */
function useSearch(query: string, reread: unknown) {
  const [result, setResult] = useState<{ query: string; list?: Conversation[]; error?: string }>({ query: "" });
  useEffect(() => {
    if (!query) return;
    const stop = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const res = await fetch(`/api/conversations?q=${encodeURIComponent(query)}`, { signal: stop.signal });
        const body = await res.json();
        setResult(res.ok ? { query, list: body } : { query, error: body.error });
      } catch {
        if (!stop.signal.aborted) setResult({ query, error: "The phx-web server did not answer." });
      }
    }, 250);
    return () => {
      clearTimeout(timer);
      stop.abort();
    };
  }, [query, reread]);
  return result.query === query ? result : undefined;
}

/** The saved conversations. Right click (or Shift+F10) on one opens its menu. */
export function History({ conversations, error, open, onReload, onOpen, onNotice }: HistoryProps) {
  const [showArchived, setShowArchived] = useState(false);
  const [menu, setMenu] = useState<{ of: Conversation; x: number; y: number }>();
  const [text, setText] = useState("");
  const [agent, setAgent] = useState<(typeof AGENTS)[number]>("all");
  const query = text.trim();
  // `conversations` changes when the list is read again (an answer ended, one was trashed): search again too.
  const found = useSearch(query, conversations);
  const all = query ? found?.list : conversations;
  const list = all?.filter((c) => agent === "all" || c.agent === agent);
  const failed = query ? found?.error : error;
  const archived = list?.filter((c) => c.archived) ?? [];
  const inArchive = !query && showArchived && archived.length > 0;
  // A search looks in the archived ones too.
  // The last one left the archive: archiving another later must not jump into it.
  if (showArchived && conversations && !conversations.some((c) => c.archived)) setShowArchived(false);
  const shown = query ? (list ?? []) : inArchive ? archived : (list?.filter((c) => !c.archived) ?? []);

  const change = async (c: Conversation, what: "archive" | "unarchive" | "delete") => {
    setMenu(undefined);
    const done = { archive: "archived", unarchive: "back in the history", delete: "moved to the trash" }[what];
    try {
      onNotice((await changeConversation(c.id, what)) ?? `"${c.title}" ${done}.`);
    } catch {
      onNotice("The phx-web server did not answer.");
    }
    await onReload();
  };
  const copy = async (c: Conversation) => {
    setMenu(undefined);
    try {
      await navigator.clipboard.writeText(referenceLink(c.id));
      onNotice(`Link to "${c.title}" copied. Paste it in a message to refer to it.`);
    } catch {
      onNotice(`Could not copy. The link is ${referenceLink(c.id)}`);
    }
  };

  return (
    <Box
      title={inArchive ? "ARCHIVED" : "HISTORY"}
      right={
        !query && archived.length ? (
          <button onClick={() => setShowArchived(!inArchive)} className="hover:text-text">
            {inArchive ? "← history" : `${shown.length} · ${archived.length} archived`}
          </button>
        ) : (
          list && shown.length
        )
      }
      grow
    >
      <div className="flex h-full min-h-0 flex-col gap-1">
        <input
          type="search"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Escape" || !text) return;
            e.stopPropagation();
            setText("");
          }}
          placeholder="search all conversations…"
          aria-label="Search all conversations"
          className="w-full shrink-0 rounded border border-line bg-transparent px-1.5 py-0.5 outline-none placeholder:text-dim focus:border-accent"
        />
        <div className="flex shrink-0 gap-1 px-0.5 text-xs">
          {AGENTS.map((a) => (
            <button key={a} aria-pressed={agent === a} onClick={() => setAgent(a)} className="rounded px-1.5 text-dim hover:text-text aria-pressed:bg-selected aria-pressed:text-text">
              {a}
            </button>
          ))}
        </div>
        {failed ? (
          <p role="alert" className="px-1.5 text-red">
            {failed}
          </p>
        ) : (
          <ul className="min-h-0 flex-1 overflow-y-auto">
            {query && !found && <li className="px-1.5 text-dim">searching…</li>}
            {list && !shown.length && <li className="px-1.5 text-dim">{query ? "nothing found" : "no conversations"}</li>}
            {shown.map((c) => (
              <li key={c.id}>
                <button
                  className={`${row} aria-[current=true]:text-accent ${menu?.of.id === c.id ? "bg-selected" : ""}`}
                  title={`${c.title} (${MARK[c.agent].name}${c.folder ? `, ${c.folder}` : ""})`}
                  aria-current={c.id === open || undefined}
                  onClick={() => onOpen(c.id)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setMenu({ of: c, x: e.clientX, y: e.clientY });
                  }}
                >
                  <span aria-label={MARK[c.agent].name} className={`shrink-0 ${MARK[c.agent].color}`}>
                    {MARK[c.agent].sign}
                  </span>
                  <span className="truncate">{c.title}</span>
                  <span className="ml-auto shrink-0 text-xs text-dim">
                    {c.folder && `${c.folder} · `}
                    {c.ago}
                  </span>
                </button>
                {query && c.snippet && <p className="line-clamp-2 px-1.5 pb-1 pl-6 text-xs text-dim">{c.snippet}</p>}
              </li>
            ))}
          </ul>
        )}
      </div>
      {menu && <Menu key={`${menu.of.id}:${menu.x}:${menu.y}`} {...menu} onClose={() => setMenu(undefined)} onCopy={copy} onChange={change} />}
    </Box>
  );
}

interface MenuProps {
  of: Conversation;
  x: number;
  y: number;
  onClose: () => void;
  onCopy: (c: Conversation) => void;
  onChange: (c: Conversation, what: "archive" | "unarchive" | "delete") => void;
}

function Menu({ of, x, y, onClose, onCopy, onChange }: MenuProps) {
  const box = useRef<HTMLDivElement>(null);
  const [sure, setSure] = useState(false);

  // Kept inside the window, with the focus on the menu itself, so no item looks chosen; the focus goes back to the row on close.
  useLayoutEffect(() => {
    const el = box.current!;
    const before = document.activeElement as HTMLElement | null;
    el.style.left = `${Math.max(8, Math.min(x, innerWidth - el.offsetWidth - 8))}px`;
    el.style.top = `${Math.max(8, Math.min(y, innerHeight - el.offsetHeight - 8))}px`;
    el.focus();
    return () => before?.focus();
  }, [x, y]);
  useEffect(() => {
    const outside = (e: Event) => !(e.target instanceof Node && box.current?.contains(e.target)) && onClose();
    const events = ["pointerdown", "wheel", "resize", "blur"];
    for (const e of events) window.addEventListener(e, outside);
    return () => events.forEach((e) => window.removeEventListener(e, outside));
  });

  const onKeyDown = (e: KeyboardEvent) => {
    const items = [...box.current!.querySelectorAll("button")];
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    if (step) items[at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length]?.focus();
    else if (e.key === "Escape" || e.key === "Tab") onClose();
    else return;
    e.preventDefault();
  };
  // The text turns red only when the next click deletes.
  const item = "group flex w-full items-center gap-2.5 rounded px-2.5 py-1.5 text-left outline-none hover:bg-selected focus:bg-selected";

  return (
    <div ref={box} role="menu" tabIndex={-1} aria-label={of.title} onKeyDown={onKeyDown} onContextMenu={(e) => e.preventDefault()} className="fixed z-50 w-60 outline-none rounded-box border border-line bg-raised p-1 shadow-xl shadow-black/60">
      <button role="menuitem" className={item} onClick={() => onCopy(of)}>
        <Icon name="link" glow="blue" className="size-3.5" /> Copy reference link
      </button>
      <button role="menuitem" className={item} onClick={() => onChange(of, of.archived ? "unarchive" : "archive")}>
        <Icon name={of.archived ? "unarchive" : "archive"} glow="yellow" className="size-3.5" /> {of.archived ? "Unarchive" : "Archive"}
      </button>
      <hr className="my-1 border-line" />
      <button role="menuitem" className={`${item} ${sure ? "text-red" : ""}`} onClick={() => (sure ? onChange(of, "delete") : setSure(true))}>
        <Icon name="trash" glow={sure ? undefined : "red"} className="size-3.5" /> {sure ? "Click again to delete" : "Delete"}
      </button>
    </div>
  );
}
