"use client";

import { type ReactNode, useEffect, useState } from "react";
import { type Book, MARK, type Passage, type SearchMode } from "@/lib/library";
import { Icon } from "../icons";

type State = { status: "loading" } | { status: "error"; message: string } | { status: "ready"; found: Passage[] };
export type SearchState = ReturnType<typeof useSearch>;

/** The search lives above the shelf and the reader, so opening a result keeps the others at hand. `inside`: the open book. */
export function useSearch(inside?: Book) {
  const [query, setQuery] = useState("");
  const [everywhere, setEverywhere] = useState(false);
  /** The question asked by meaning; typing something else goes back to words. */
  const [asked, setAsked] = useState("");
  const [state, setState] = useState<State>({ status: "loading" });
  const [again, setAgain] = useState(0);
  const text = query.trim();
  const mode: SearchMode = asked && asked === text ? "meaning" : "words";
  const book = inside && !everywhere ? inside.slug : "";

  useEffect(() => {
    if (text.length < 2) return;
    const stop = new AbortController();
    if (mode === "meaning") setState({ status: "loading" });
    const wait = setTimeout(
      async () => {
        try {
          const res = await fetch(`/api/library/search?${new URLSearchParams({ q: text, mode, book })}`, { signal: stop.signal });
          const body = await res.json();
          setState(res.ok ? { status: "ready", found: body } : { status: "error", message: body.error });
        } catch {
          if (!stop.signal.aborted) setState({ status: "error", message: "O servidor do phx-web não respondeu." });
        }
      },
      mode === "words" ? 180 : 0,
    );
    return () => {
      clearTimeout(wait);
      stop.abort();
    };
  }, [text, mode, book, again]);

  return { query, setQuery, text, mode, setMode: (m: SearchMode) => setAsked(m === "meaning" ? text : ""), everywhere, setEverywhere, state, retry: () => setAgain(again + 1) };
}

interface Props {
  search: SearchState;
  books: Book[];
  inside?: Book;
  onOpen: (slug: string, page: number) => void;
}

/** By words while typing; Enter asks by meaning, which takes a few seconds. */
export function Search({ search, books, inside, onOpen }: Props) {
  const { query, setQuery, text, mode, setMode, everywhere, setEverywhere, state, retry } = search;
  return (
    <div>
      <label className="flex items-center gap-2 rounded border border-line bg-bg px-2.5 py-1.5 focus-within:border-accent">
        <Icon name="search" className="text-dim" />
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing && text.length > 1) setMode("meaning");
          }}
          maxLength={300}
          placeholder={inside ? "buscar no livro" : "buscar nos livros ou fazer uma pergunta"}
          aria-label="Buscar nos livros"
          className="min-w-0 flex-1 bg-transparent text-white outline-none placeholder:text-dim"
        />
        {query && (
          <button aria-label="Limpar a busca" onClick={() => setQuery("")} className="group rounded p-0.5 hover:bg-selected">
            <Icon name="close" glow="red" className="size-3.5" />
          </button>
        )}
      </label>

      {text.length > 1 && (
        <>
          <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
            <Choice label="Tipo de busca" value={mode} options={{ words: "palavras", meaning: "significado ⏎" }} onChange={setMode} />
            {inside && <Choice label="Onde buscar" value={everywhere ? "all" : "this"} options={{ this: "neste livro", all: "em todos" }} onChange={(w) => setEverywhere(w === "all")} />}
          </div>
          <div aria-live="polite" className="mt-3 text-xs">
            {state.status === "loading" && <p className="text-dim">{mode === "meaning" ? "lendo pelo significado, leva uns segundos…" : "buscando…"}</p>}
            {state.status === "error" && (
              <p className="text-red">
                {state.message}{" "}
                <button onClick={retry} className="font-bold text-text underline">
                  Tentar de novo
                </button>
              </p>
            )}
            {state.status === "ready" && !state.found.length && <p className="text-dim">Nenhum trecho com {text.includes(" ") ? "essas palavras" : "essa palavra"}.{mode === "words" && " Enter busca pelo significado, em qualquer língua."}</p>}
            {state.status === "ready" && (
              <ul className="space-y-1">
                {state.found.map((f) => (
                  <li key={`${f.slug}:${f.page}`}>
                    <button onClick={() => onOpen(f.slug, f.page)} className="block w-full rounded px-2 py-1.5 text-left hover:bg-selected">
                      <span className="flex items-baseline gap-2">
                        <span className="min-w-0 flex-1 truncate font-bold text-white">{f.slug === inside?.slug ? `página ${f.page}` : books.find((b) => b.slug === f.slug)?.title}</span>
                        {f.slug !== inside?.slug && <span className="shrink-0 text-accent">p. {f.page}</span>}
                      </span>
                      <span className="mt-0.5 block break-words text-dim">{marked(f.text)}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function marked(text: string): ReactNode[] {
  return text.split(MARK[0]).flatMap((piece, i) => {
    if (!i) return [piece];
    const [word, rest] = piece.split(MARK[1]);
    return [
      <mark key={i} className="bg-transparent font-bold text-accent">
        {word}
      </mark>,
      rest,
    ];
  });
}

export function Choice<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: Record<T, string>; onChange: (value: T) => void }) {
  return (
    <div role="group" aria-label={label} className="flex w-fit rounded border border-line p-0.5 text-xs">
      {(Object.keys(options) as T[]).map((o) => (
        <button key={o} aria-pressed={o === value} onClick={() => onChange(o)} className="rounded-sm px-2 py-0.5 whitespace-nowrap text-dim hover:text-text aria-pressed:bg-selected aria-pressed:text-white">
          {options[o]}
        </button>
      ))}
    </div>
  );
}
