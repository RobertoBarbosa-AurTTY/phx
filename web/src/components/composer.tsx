"use client";

import { useEffect, useRef, useState } from "react";
import { RUN_AT_ONCE } from "@/lib/commands";
import type { Command, Picture } from "@/lib/engine";
import { Icon } from "./icons";

export interface Draft {
  text: string;
  images: Picture[];
  reply?: { id: string; excerpt: string };
  /** The sent prompt this text takes the place of; `pictures`: it had some, which do not come back. */
  editing?: { id: string; pictures: boolean };
  /** A side question: answered, then dropped from the conversation. */
  aside?: boolean;
}
export const EMPTY: Draft = { text: "", images: [] };

interface Props {
  draft: Draft;
  onChange: (draft: Draft) => void;
  /** `text` when it is not the draft: a command picked in the menu. */
  onSend: (text?: string) => void;
  onStop: () => void;
  onToggleMode: () => void;
  onProblem: (text: string) => void;
  commands: Command[];
  busy: boolean;
  /** Agents are running: stop is offered even with no answer being written. */
  agents?: boolean;
  /** Why this tab cannot take side questions, when it cannot. */
  noAside?: string;
  /** The last message sent, for ↑. */
  last?: string;
  placeholder: string;
  voice: { on: boolean; toggle: () => void };
  inputRef: React.RefObject<HTMLTextAreaElement | null>;
}

const MIMES = ["image/png", "image/jpeg", "image/webp", "image/gif"];
/** The API's limit is per picture: a bigger one, or of another kind, is drawn again as JPEG. */
async function readPicture(file: Blob): Promise<Picture> {
  const bitmap = await createImageBitmap(file);
  let { width, height } = bitmap;
  let blob = file;
  if (!MIMES.includes(file.type) || file.size > 3_500_000) {
    const scale = Math.min(1, 2000 / Math.max(width, height));
    [width, height] = [Math.round(width * scale), Math.round(height * scale)];
    const canvas = new OffscreenCanvas(width, height);
    canvas.getContext("2d")!.drawImage(bitmap, 0, 0, width, height);
    blob = await canvas.convertToBlob({ type: "image/jpeg", quality: 0.85 });
  }
  const url = await new Promise<string>((done, fail) => {
    const reader = new FileReader();
    reader.onload = () => done(reader.result as string);
    reader.onerror = () => fail(reader.error);
    reader.readAsDataURL(blob);
  });
  return { mime: blob.type, data: url.slice(url.indexOf(",") + 1), width, height };
}

/** The message box. "/" at the start opens the commands, "@" the files of the folder. */
export function Composer({ draft, onChange, onSend, onStop, onToggleMode, onProblem, commands, busy, noAside, last, placeholder, voice, inputRef, agents }: Props) {
  const value = draft.text;
  const [index, setIndex] = useState(0);
  const [dismissed, setDismissed] = useState(false);
  const [cursor, setCursor] = useState(0);
  const [files, setFiles] = useState<string[]>([]);
  const list = useRef<HTMLUListElement>(null);
  const latest = useRef(draft);
  latest.current = draft;

  const command = /^\/([\w:-]*)$/.exec(value)?.[1]?.toLowerCase();
  const file = command === undefined ? /(?:^|\s)@([^\s@]*)$/.exec(value.slice(0, cursor))?.[1] : undefined;
  const found = command === undefined ? [] : commands.filter((c) => c.name.toLowerCase().includes(command)).sort((a, b) => Number(!a.name.startsWith(command)) - Number(!b.name.startsWith(command)));
  const matches: { key: string; head: string; text: string }[] = dismissed ? [] : command !== undefined ? found.map((c) => ({ key: c.name, head: c.name, text: c.description })) : file !== undefined ? files.map((f) => ({ key: f, head: f, text: "" })) : [];
  const selected = Math.min(index, matches.length - 1);

  useEffect(() => {
    if (file === undefined) return setFiles([]);
    const stop = new AbortController();
    const wait = setTimeout(async () => {
      try {
        const res = await fetch(`/api/phx/files?${new URLSearchParams({ q: file })}`, { signal: stop.signal });
        if (res.ok) setFiles(await res.json());
      } catch {}
    }, 80);
    return () => {
      clearTimeout(wait);
      stop.abort();
    };
  }, [file]);

  // As tall as the text, up to about eight lines.
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [value, inputRef]);

  useEffect(() => {
    list.current?.children[selected]?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const change = (text: string, at = text.length) => {
    setIndex(0);
    setDismissed(false);
    setCursor(at);
    onChange({ ...draft, text });
    inputRef.current?.focus();
  };
  const pick = (i: number, run: boolean) => {
    const { key } = matches[i]!;
    if (file !== undefined) {
      const start = cursor - file.length;
      const text = `${value.slice(0, start)}${key} ${value.slice(cursor)}`;
      const at = start + key.length + 1;
      change(text, at);
      requestAnimationFrame(() => inputRef.current?.setSelectionRange(at, at));
    } else if (run && RUN_AT_ONCE.has(key)) onSend(`/${key}`);
    else change(`/${key} `);
  };
  const addPictures = async (list: File[]) => {
    try {
      const images = await Promise.all(list.map(readPicture));
      onChange({ ...latest.current, images: [...latest.current.images, ...images] });
    } catch {
      onProblem("Could not read this picture.");
    }
  };
  const picturesOf = (data: DataTransfer) => [...data.files].filter((f) => f.type.startsWith("image/"));

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (matches.length) {
      const move = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
      if (move) {
        e.preventDefault();
        return setIndex((selected + move + matches.length) % matches.length);
      }
      if ((e.key === "Enter" && !e.shiftKey) || (e.key === "Tab" && !e.shiftKey)) {
        e.preventDefault();
        return pick(selected, e.key === "Enter");
      }
      if (e.key === "Escape") {
        // Only the menu closes: the answer being written goes on.
        e.stopPropagation();
        return setDismissed(true);
      }
    }
    // While it answers, Esc stops it first.
    if (e.key === "Escape" && draft.editing && !busy) {
      e.stopPropagation();
      return onChange(EMPTY);
    }
    if (e.key === "ArrowUp" && !value && last) {
      e.preventDefault();
      return change(last);
    }
    if (e.key === "Tab" && e.shiftKey) {
      e.preventDefault();
      return onToggleMode();
    }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      onSend();
    }
  };
  const empty = !value.trim() && !draft.images.length;

  return (
    <div
      className="relative w-full"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        void addPictures(picturesOf(e.dataTransfer));
      }}
    >
      {matches.length > 0 && (
        <ul id="commands" ref={list} role="listbox" aria-label={file === undefined ? "Commands" : "Files"} className="absolute inset-x-0 bottom-full z-10 mb-2 max-h-64 overflow-y-auto rounded-box border border-line bg-raised p-1 shadow-2xl shadow-black/60">
          {matches.map((c, i) => (
            <li
              key={c.key}
              id={`command-${i}`}
              role="option"
              aria-selected={i === selected}
              onMouseDown={(e) => {
                e.preventDefault();
                pick(i, true);
              }}
              onMouseMove={() => setIndex(i)}
              className="flex cursor-pointer gap-4 rounded px-2.5 py-1.5 aria-selected:bg-selected"
            >
              <span className={`shrink-0 font-bold text-white ${file === undefined ? "w-36 truncate" : ""}`}>
                <span className="text-accent">{file === undefined ? "/" : "@"}</span>
                {c.head}
              </span>
              <span className="truncate text-dim">{c.text}</span>
            </li>
          ))}
        </ul>
      )}
      <div className={`rounded-lg border bg-panel/90 transition-colors focus-within:border-accent ${draft.aside ? "border-yellow focus-within:border-yellow" : "border-line"}`}>
        {draft.editing && (
          <p className="flex items-center gap-2 border-b border-line px-4 py-1.5 text-xs text-yellow">
            <Icon name="edit" className="size-3.5" />
            <span className="min-w-0">editing a sent message: it and what followed will be replaced; changed files stay{draft.editing.pictures && "; attach its pictures again"}</span>
            <button onClick={() => onChange(EMPTY)} aria-label="Cancel the edit" className="group ml-auto rounded p-0.5 hover:bg-selected">
              <Icon name="close" glow="red" className="size-3.5" />
            </button>
          </p>
        )}
        {draft.reply && (
          <p className="flex items-center gap-2 border-b border-line px-4 py-1.5 text-xs text-dim">
            <Icon name="reply" className="size-3.5 text-accent" />
            <span className="min-w-0 truncate">{draft.reply.excerpt}</span>
            <button onClick={() => onChange({ ...draft, reply: undefined })} aria-label="Do not reply to it" className="group ml-auto rounded p-0.5 hover:bg-selected">
              <Icon name="close" glow="red" className="size-3.5" />
            </button>
          </p>
        )}
        {draft.images.length > 0 && (
          <ul aria-label="Pictures" className="flex flex-wrap gap-2 px-4 pt-3">
            {draft.images.map((p, i) => (
              <li key={i} className="relative">
                {/* eslint-disable-next-line @next/next/no-img-element */}
                <img src={`data:${p.mime};base64,${p.data}`} alt={`Picture ${i + 1}, ${p.width}×${p.height}`} className="h-16 rounded border border-line" />
                <button onClick={() => onChange({ ...draft, images: draft.images.filter((_, n) => n !== i) })} aria-label={`Remove picture ${i + 1}`} className="group absolute -top-1.5 -right-1.5 rounded-full border border-line bg-raised p-0.5">
                  <Icon name="close" glow="red" className="size-3" />
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-start gap-2.5 px-4 pt-3.5">
          <span aria-hidden className={`font-bold select-none ${draft.aside ? "text-yellow" : "text-accent"}`}>
            ❯
          </span>
          <textarea
            ref={inputRef}
            autoFocus
            rows={1}
            value={value}
            onChange={(e) => change(e.target.value, e.target.selectionStart)}
            onSelect={(e) => setCursor(e.currentTarget.selectionStart)}
            onPaste={(e) => {
              const pictures = picturesOf(e.clipboardData);
              if (!pictures.length) return;
              e.preventDefault();
              void addPictures(pictures);
            }}
            onKeyDown={onKeyDown}
            placeholder={placeholder}
            aria-label="Message"
            role="combobox"
            aria-autocomplete="list"
            aria-expanded={matches.length > 0}
            aria-controls="commands"
            aria-activedescendant={matches.length ? `command-${selected}` : undefined}
            className="w-full resize-none bg-transparent text-white caret-accent outline-none placeholder:text-dim"
          />
        </div>
        <div className="flex items-center gap-1 px-2.5 pt-2 pb-2.5 text-xs text-dim">
          {(
            [
              ["@", "file"],
              ["/", "command"],
              ["!", "shell"],
            ] as const
          ).map(([key, label]) => (
            <button key={key} onClick={() => change(key === "@" && value ? `${value.replace(/\s*$/, " ")}@` : key)} className="rounded px-1.5 py-1 hover:bg-selected hover:text-text">
              <span className="font-bold text-accent">{key}</span> {label}
            </button>
          ))}
          {/* phx's corner switch. It stays where it was put, message after message. */}
          <div role="group" aria-label="Where the message goes" className="ml-auto flex rounded border border-line p-0.5">
            {(
              [
                [false, "context", "The message is part of the conversation"],
                [true, "aside", noAside ?? "A side question: it is answered, and leaves the conversation with the next message in context"],
              ] as const
            ).map(([aside, label, title]) => (
              <button
                key={label}
                onClick={() => {
                  onChange({ ...draft, aside });
                  inputRef.current?.focus();
                }}
                disabled={aside && !!noAside}
                aria-pressed={!!draft.aside === aside}
                title={title}
                className={`rounded-sm px-2 py-0.5 enabled:hover:text-text disabled:cursor-not-allowed disabled:opacity-50 aria-pressed:font-bold ${aside ? "aria-pressed:bg-yellow aria-pressed:text-bg" : "aria-pressed:bg-selected aria-pressed:text-text"}`}
              >
                {label}
              </button>
            ))}
          </div>
          <button onClick={voice.toggle} aria-label="Modo voz" aria-pressed={voice.on} title="Modo voz" className="ml-1 rounded bg-selected p-1.5 text-text hover:bg-line aria-pressed:bg-accent aria-pressed:text-bg">
            <Icon name="mic" />
          </button>
          {/* Always there while it answers, so that one click stops it, whatever is written. */}
          {(busy || agents) && (
            <button onClick={onStop} aria-label="Stop the answer" title="Stop (Esc)" className="ml-1 rounded bg-selected p-1.5 text-red hover:bg-line">
              <Icon name="stop" />
            </button>
          )}
          {(!busy || !empty) && (
            <button onClick={() => onSend()} disabled={empty} aria-label={busy ? "Add to the queue" : "Send"} title={busy ? "Add to the queue (Enter)" : "Send (Enter)"} className="ml-1 rounded bg-accent p-1.5 text-bg transition-colors disabled:cursor-default disabled:bg-selected disabled:text-dim">
              <Icon name="send" />
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
