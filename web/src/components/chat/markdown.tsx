"use client";

import { bookHref } from "@/lib/library";
import Link from "next/link";
import { type ReactNode, isValidElement, memo, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import rehypeHighlight from "rehype-highlight";
import remarkGfm from "remark-gfm";
import { youtube } from "../../lib/youtube";
import { Icon } from "../icons";
import { Video } from "./video";

type Node = { type: string; value?: string; url?: string; children?: Node[]; data?: { hProperties?: Record<string, string> } };

const CITATION = /library:([\w.-]+)#p(\d+)/g;
/** phx's citations, `library:<book>#p<page>`, become links to the page in the reader. */
function citations() {
  const walk = (node: Node) => {
    node.children = node.children?.flatMap((child): Node[] => {
      if (child.type !== "text" && child.type !== "inlineCode") {
        if (child.type !== "link") walk(child);
        return [child];
      }
      const text = child.value ?? "";
      const out: Node[] = [];
      let at = 0;
      for (const m of text.matchAll(CITATION)) {
        if (m.index > at) out.push({ type: child.type, value: text.slice(at, m.index) });
        out.push({ type: "link", url: bookHref(m[1]!, m[2]), children: [{ type: "text", value: `${m[1]} p. ${m[2]}` }] });
        at = m.index + m[0].length;
      }
      if (!out.length) return [child];
      if (at < text.length) out.push({ type: child.type, value: text.slice(at) });
      return out;
    });
  };
  return walk;
}

const CALLOUT = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*\n?/i;
/** `> [!NOTE]` and its family: the name goes to the quote, which draws it as a title. */
function callouts() {
  return (tree: Node) => {
    for (const node of tree.children ?? []) {
      const first = node.type === "blockquote" ? node.children?.[0]?.children?.[0] : undefined;
      const kind = first?.type === "text" ? CALLOUT.exec(first.value ?? "") : null;
      if (!kind) continue;
      first!.value = first!.value!.slice(kind[0].length);
      node.data = { hProperties: { "data-callout": kind[1]!.toLowerCase() } };
    }
  };
}

const textOf = (node: ReactNode): string =>
  typeof node === "string" || typeof node === "number" ? String(node) : Array.isArray(node) ? node.map(textOf).join("") : isValidElement<{ children?: ReactNode }>(node) ? textOf(node.props.children) : "";

export function CopyButton({ text, label = "Copy" }: { text: string; label?: string }) {
  const [done, setDone] = useState(false);
  return (
    <button
      onClick={async () => {
        await navigator.clipboard.writeText(text);
        setDone(true);
        setTimeout(() => setDone(false), 1500);
      }}
      aria-label={label}
      title={label}
      className="group rounded p-1 hover:bg-selected"
    >
      <Icon name={done ? "check" : "copy"} glow={done ? undefined : "blue"} className={`size-3.5 ${done ? "text-green" : ""}`} />
      <span role="status" className="sr-only">
        {done && "copied"}
      </span>
    </button>
  );
}

/** ```chart ("Label: number") and ```progress ("Label: 45%" or "Label: 3/10"), as phx's prompt teaches the model. */
function Bars({ text, progress }: { text: string; progress: boolean }) {
  let title = "";
  const rows = text.split("\n").flatMap((line) => {
    const m = /^\s*(.+?):\s*(.+?)\s*$/.exec(line);
    if (!m) return [];
    if (m[1]!.toLowerCase() === "title") return (title = m[2]!), [];
    const [a = NaN, b] = m[2]!.replace(/[^\d./-]/g, "").split("/").map(Number);
    return Number.isFinite(a) ? [{ label: m[1]!, shown: m[2]!, value: progress ? (b ? a / b : a / 100) : a }] : [];
  });
  const max = progress ? 1 : Math.max(...rows.map((r) => r.value), 0) || 1;
  if (!rows.length) return <pre className="p-3 whitespace-pre-wrap">{text}</pre>;
  return (
    <figure className="my-3 rounded-box border border-line p-3">
      {title && <figcaption className="mb-2 font-bold text-white">{title}</figcaption>}
      <dl className="grid grid-cols-[minmax(0,auto)_1fr_auto] items-center gap-x-3 gap-y-1.5">
        {rows.map((r, i) => (
          <div key={i} className="contents">
            <dt className="truncate">{r.label}</dt>
            <dd aria-hidden className={`h-2 rounded-full ${progress ? "bg-line" : ""}`}>
              <span className={`block h-full rounded-full ${progress ? "bg-green" : "bg-accent"}`} style={{ width: `${Math.min(100, Math.max(0, (r.value / max) * 100))}%` }} />
            </dd>
            <dd className="text-right text-dim tabular-nums">{r.shown}</dd>
          </div>
        ))}
      </dl>
    </figure>
  );
}

const IMAGE = /\.(png|jpe?g|gif|webp|bmp)$/i;
const components: Components = {
  a({ href = "", children }) {
    if (href.startsWith("/learning?") || href.startsWith("/library?"))
      return (
        <Link href={href as "/learning"} className="text-blue hover:underline">
          <Icon name="book" className="mr-1 inline size-3.5 align-[-0.15em]" />
          {children}
        </Link>
      );
    const video = youtube(href);
    if (video) return <Video {...video}>{children}</Video>;
    if (/^(https?|mailto):/i.test(href))
      return (
        <a href={href} target="_blank" rel="noreferrer" className="text-blue underline decoration-blue/40 underline-offset-2 hover:decoration-blue">
          {children}
        </a>
      );
    return (
      <span title={href} className="text-blue">
        {children}
      </span>
    );
  },
  // Only files of this computer are drawn: loading an address from an answer would tell its owner about it.
  img({ src, alt }) {
    const file = typeof src === "string" ? src : "";
    if (/^https?:/i.test(file) || !IMAGE.test(file))
      return (
        <a href={/^https?:/i.test(file) ? file : undefined} target="_blank" rel="noreferrer" className="text-blue">
          [image: {alt || file}]
        </a>
      );
    const url = `/api/phx/image?${new URLSearchParams({ src: decodeURIComponent(file) })}`;
    return (
      <a href={url} target="_blank" rel="noreferrer">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src={url} alt={alt ?? ""} className="my-2 max-h-96 max-w-full rounded-box border border-line" />
      </a>
    );
  },
  pre({ children }) {
    const code = isValidElement<{ className?: string; children?: ReactNode }>(children) ? children.props : {};
    const lang = /language-([\w+-]+)/.exec(code.className ?? "")?.[1] ?? "";
    const text = textOf(code.children).replace(/\n$/, "");
    if (lang === "chart" || lang === "progress") return <Bars text={text} progress={lang === "progress"} />;
    return (
      <div className="my-3 overflow-hidden rounded-box border border-line bg-bg">
        <div className="flex items-center justify-between border-b border-line py-0.5 pr-1.5 pl-3 text-xs text-dim">
          {lang || "text"}
          <CopyButton text={text} label="Copy the code" />
        </div>
        <pre tabIndex={0} className="overflow-x-auto p-3">
          {children}
        </pre>
      </div>
    );
  },
  table({ children }) {
    return (
      <div tabIndex={0} className="my-3 overflow-x-auto rounded-box border border-line">
        <table>{children}</table>
      </div>
    );
  },
};
const remark = [remarkGfm, citations, callouts];
const rehype = [[rehypeHighlight, { plainText: ["chart", "progress", "text"] }]] as never;
/** Windows of phx's own links stay; the rest follows the library's safe list. */
export const Prose = memo(function Prose({ text }: { text: string }) {
  return (
    <div className="prose min-w-0 break-words">
      <Markdown remarkPlugins={remark} rehypePlugins={rehype} components={components}>
        {text}
      </Markdown>
    </div>
  );
});
