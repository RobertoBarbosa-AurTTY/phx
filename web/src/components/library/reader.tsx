"use client";

import { type ReactNode, useEffect, useRef, useState } from "react";
import { type Book, citation, type Heading, imageUrl } from "@/lib/library";
import { Icon } from "../icons";
import { Choice } from "./search";

type Look = "dark" | "light" | "text";
const LOOKS: Record<Look, string> = { dark: "escura", light: "clara", text: "texto" };
const SAVED = "phx.library.look";
/** Width of a page for each 1 of height, about: technical books are all close to it. */
const RATIO = 0.77;
const GAP = 16;
const ZOOMS = [1, 1.25, 1.5, 1.8, 2.2, 2.8];

interface Props {
  book: Book;
  page: number;
  onPage: (page: number) => void;
  onClose: () => void;
  /** What is typed in the search takes the place of the table of contents. */
  searching: boolean;
  search: ReactNode;
}

/** An open book: the real pages of the PDF, or their text. Two side by side when there is room, like phx's reader. */
export function Reader({ book, page, onPage, onClose, searching, search }: Props) {
  const [look, setLook] = useState<Look>(book.pdf ? "dark" : "text");
  const [zoom, setZoom] = useState(0);
  // undefined = what the window has room for: open on a desktop, closed on a phone.
  const [side, setSide] = useState<boolean>();
  const [toc, setToc] = useState<Heading[]>();
  const [copied, setCopied] = useState(false);
  const [room, setRoom] = useState({ w: 0, h: 0 });
  const desk = useRef<HTMLDivElement>(null);
  /** Going back by scrolling lands at the end of the page before, as if the book were one long text. */
  const toEnd = useRef(false);

  useEffect(() => {
    const saved = localStorage.getItem(SAVED);
    if (book.pdf && saved && Object.hasOwn(LOOKS, saved)) setLook(saved as Look);
  }, [book]);
  useEffect(() => {
    const stop = new AbortController();
    fetch(`/api/library/${encodeURIComponent(book.slug)}`, { signal: stop.signal })
      .then((r) => (r.ok ? r.json() : []))
      .then(setToc, () => stop.signal.aborted || setToc([]));
    return () => stop.abort();
  }, [book]);
  useEffect(() => {
    const watch = new ResizeObserver(([e]) => setRoom({ w: e!.contentRect.width, h: e!.contentRect.height }));
    watch.observe(desk.current!);
    desk.current!.focus({ preventScroll: true });
    return () => watch.disconnect();
  }, []);

  const height = Math.min(room.h, room.w / RATIO) * ZOOMS[zoom]!;
  const size = 13 * ZOOMS[zoom]!;
  const column = 76 * size * 0.6 + 48; // a line of these books fits in one line here
  const spread = look === "text" ? 2 * column + GAP <= room.w : room.w > 0 && 2 * height * RATIO + GAP <= room.w;
  const step = spread ? 2 : 1;
  const shown = spread && page < book.pages ? [page, page + 1] : [page];
  const last = shown.at(-1)!;
  const turn = (by: number) => {
    const next = Math.min(book.pages, Math.max(1, page + by));
    if (next !== page && !(by > 0 && last === book.pages)) onPage(next);
  };

  useEffect(() => {
    const el = desk.current!;
    el.scrollTo(0, toEnd.current ? el.scrollHeight : 0);
    toEnd.current = false;
  }, [page]);
  // The next pages are asked for before they are needed, once the reader stops on this one.
  useEffect(() => {
    if (look === "text" || !room.w) return;
    const wait = setTimeout(() => {
      for (const p of [last + 1, ...(spread ? [last + 2] : []), page - 1]) if (p >= 1 && p <= book.pages) new Image().src = imageUrl(book, p, "page");
    }, 350);
    return () => clearTimeout(wait);
  }, [book, page, last, spread, look, room.w]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(shown.map((p) => citation(book.slug, p)).join(" "));
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };

  // The keys of phx's reader.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented || document.querySelector("dialog[open]")) return;
      const on = e.target as HTMLElement;
      if (on.closest("input, textarea") || (e.key === " " && on.closest("button, a"))) return;
      const el = desk.current!;
      const line = 70;
      if (e.key === "ArrowLeft" || e.key === "h" || e.key === "PageUp") turn(-step);
      else if (e.key === "ArrowRight" || e.key === "l" || e.key === "PageDown" || e.key === " ") turn(step);
      else if (e.key === "ArrowDown" || e.key === "j") {
        if (el.scrollTop + el.clientHeight < el.scrollHeight - 2) el.scrollBy(0, line);
        else if (!e.repeat) turn(step);
      } else if (e.key === "ArrowUp" || e.key === "k") {
        if (el.scrollTop > 0) el.scrollBy(0, -line);
        else if (!e.repeat && page > 1) {
          toEnd.current = true;
          turn(-step);
        }
      } else if (e.key === "+" || e.key === "=") setZoom((z) => Math.min(ZOOMS.length - 1, z + 1));
      else if (e.key === "-") setZoom((z) => Math.max(0, z - 1));
      else if (e.key === "b") onClose();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const tool = "group grid size-7 place-items-center rounded hover:bg-selected disabled:pointer-events-none disabled:opacity-35";
  const toggleSide = () => setSide((open) => !(open ?? window.matchMedia("(min-width: 64rem)").matches));
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b border-line bg-panel px-3 py-1.5">
        <button onClick={onClose} title="Voltar aos livros (Esc)" className="group flex items-center gap-1.5 rounded px-1.5 py-1 text-xs text-dim hover:bg-selected hover:text-text">
          <Icon name="back" glow="accent" /> livros
        </button>
        <button onClick={toggleSide} aria-label="Mostrar ou esconder o sumário e a busca" aria-controls="book-side" title="Sumário e busca" className={tool}>
          <Icon name="toc" glow="accent" />
        </button>
        <h1 className="min-w-0 flex-1 basis-40 truncate font-bold text-white">
          {book.title}
          {book.author && <span className="font-normal text-dim"> · {book.author}</span>}
        </h1>
        <div className="flex items-center gap-1 text-xs">
          <button aria-label="Página anterior" title="Anterior (←)" disabled={page <= 1} onClick={() => turn(-step)} className={tool}>
            <Icon name="prev" glow="accent" />
          </button>
          <PageBox key={page} page={page} total={book.pages} onPage={onPage} />
          <button aria-label="Próxima página" title="Próxima (→)" disabled={last >= book.pages} onClick={() => turn(step)} className={tool}>
            <Icon name="next" glow="accent" />
          </button>
        </div>
        <div className="flex items-center gap-1">
          <button aria-label="Diminuir" title="Diminuir (-)" disabled={!zoom} onClick={() => setZoom(zoom - 1)} className={tool}>
            <Icon name="minus" glow="accent" />
          </button>
          <button aria-label="Aumentar" title="Aumentar (+)" disabled={zoom === ZOOMS.length - 1} onClick={() => setZoom(zoom + 1)} className={tool}>
            <Icon name="plus" glow="accent" />
          </button>
        </div>
        {book.pdf && (
          <Choice
            label="Aparência da página"
            value={look}
            options={LOOKS}
            onChange={(l) => {
              setLook(l);
              localStorage.setItem(SAVED, l);
            }}
          />
        )}
        <button onClick={copy} title="Copia a citação da página: cole no phx para perguntar sobre ela" className="group flex items-center gap-1.5 rounded px-1.5 py-1 text-xs text-dim hover:bg-selected hover:text-text">
          <Icon name="copy" glow="green" /> <span aria-live="polite">{copied ? "copiado" : "citar"}</span>
        </button>
      </div>

      <div className="relative flex min-h-0 flex-1">
        <aside
          id="book-side"
          aria-label="Sumário e busca"
          className={`absolute inset-y-0 left-0 z-10 w-80 max-w-[88vw] flex-col gap-3 border-r border-line bg-panel p-3 lg:static ${side === undefined ? "hidden lg:flex" : side ? "flex" : "hidden"}`}
        >
          <div className={searching ? "min-h-0 flex-1 overflow-y-auto" : "shrink-0"}>{search}</div>
          {!searching && <Contents toc={toc} page={last} onOpen={onPage} />}
        </aside>

        <main className="flex min-w-0 flex-1 p-3">
          <div ref={desk} tabIndex={-1} className="min-w-0 flex-1 overflow-auto outline-none">
            <div className="m-auto flex min-h-full w-fit items-center" style={{ gap: GAP }}>
              {room.w > 0 &&
                shown.map((p) =>
                  look === "text" ? <TextPage key={p} book={book} page={p} size={size} width={Math.min(column, room.w)} /> : <ImagePage key={p} book={book} page={p} height={height} dark={look === "dark"} />,
                )}
            </div>
          </div>
        </main>
      </div>
    </div>
  );
}

function PageBox({ page, total, onPage }: { page: number; total: number; onPage: (page: number) => void }) {
  const [text, setText] = useState(String(page));
  const go = () => {
    const n = Number(text);
    if (Number.isInteger(n) && n >= 1 && n <= total) onPage(n);
    else setText(String(page));
  };
  return (
    <label className="flex items-center gap-1.5 text-dim">
      <input
        value={text}
        inputMode="numeric"
        aria-label="Ir para a página"
        onChange={(e) => setText(e.target.value.replace(/\D/g, ""))}
        onFocus={(e) => e.target.select()}
        onBlur={go}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        className="w-12 rounded border border-line bg-bg px-1.5 py-0.5 text-center text-white outline-none focus:border-accent"
      />
      de {total}
    </label>
  );
}

function ImagePage({ book, page, height, dark }: { book: Book; page: number; height: number; dark: boolean }) {
  const [state, setState] = useState<"loading" | "ready" | "error">("loading");
  return (
    <div className="relative shrink-0 overflow-hidden rounded-sm bg-raised" style={{ height, minWidth: state === "ready" ? undefined : height * RATIO }}>
      {state !== "ready" && <p className={`absolute inset-0 grid place-content-center text-xs ${state === "error" ? "text-red" : "text-dim"}`}>{state === "error" ? "Não consegui abrir esta página." : `página ${page}…`}</p>}
      {/* eslint-disable-next-line @next/next/no-img-element -- drawn by our own route, already in the right size */}
      <img
        src={imageUrl(book, page, "page")}
        alt={`Página ${page}. O modo “texto” mostra o que está escrito.`}
        ref={(img) => {
          if (img?.complete && img.naturalWidth) setState("ready");
        }}
        onLoad={() => setState("ready")}
        onError={() => setState("error")}
        // Inverted, white paper becomes the gray of the panel; turning the hue back keeps the colors of the figures.
        className={`h-full max-w-none ${state === "ready" ? "" : "opacity-0"} ${dark ? "[filter:invert(0.9)_hue-rotate(180deg)]" : ""}`}
      />
    </div>
  );
}

function TextPage({ book, page, size, width }: { book: Book; page: number; size: number; width: number }) {
  const [text, setText] = useState<string>();
  const [error, setError] = useState("");
  useEffect(() => {
    const stop = new AbortController();
    fetch(`/api/library/${encodeURIComponent(book.slug)}/${page}`, { signal: stop.signal })
      .then(async (r) => {
        const body = await r.json();
        if (r.ok) setText(body.text);
        else setError(body.error);
      })
      .catch(() => stop.signal.aborted || setError("O servidor do phx-web não respondeu."));
    return () => stop.abort();
  }, [book, page]);
  return (
    <article aria-label={`Página ${page}`} style={{ width, fontSize: size }} className="shrink-0 self-start rounded-sm bg-panel px-6 py-5 leading-relaxed">
      {error ? <p className="text-red">{error}</p> : text === undefined ? <p className="text-dim">página {page}…</p> : text.trim() ? <p className="break-words whitespace-pre-wrap">{text}</p> : <p className="text-dim">Página sem texto: uma figura ou uma página em branco.</p>}
      <p className="mt-5 text-center text-xs text-dim">— {page} —</p>
    </article>
  );
}

function Contents({ toc, page, onOpen }: { toc?: Heading[]; page: number; onOpen: (page: number) => void }) {
  const list = useRef<HTMLElement>(null);
  const here = toc?.findLastIndex((h) => h.page <= page) ?? -1;
  // Keeps where the reader is in sight, without moving the page.
  useEffect(() => {
    const nav = list.current;
    const item = nav?.querySelector<HTMLElement>("[aria-current]");
    if (nav && item) nav.scrollTop += item.getBoundingClientRect().top - nav.getBoundingClientRect().top - nav.clientHeight / 3;
  }, [here, toc]);
  if (!toc) return <p className="text-xs text-dim">lendo o sumário…</p>;
  if (!toc.length) return <p className="text-xs text-dim">Este livro não tem sumário.</p>;
  return (
    <nav ref={list} aria-label="Sumário" className="min-h-0 flex-1 overflow-y-auto text-xs">
      {toc.map((h, i) => (
        <button
          key={i}
          aria-current={i === here ? "location" : undefined}
          onClick={() => onOpen(h.page)}
          style={{ paddingLeft: 8 + h.depth * 12 }}
          className={`flex w-full items-baseline gap-2 rounded py-1 pr-2 text-left hover:bg-selected aria-[current=location]:bg-selected aria-[current=location]:text-accent ${h.depth ? "text-dim" : "font-bold text-text"}`}
        >
          <span className="min-w-0 flex-1 break-words">{h.title}</span>
          <span className="shrink-0 font-normal text-dim">{h.page}</span>
        </button>
      ))}
    </nav>
  );
}
