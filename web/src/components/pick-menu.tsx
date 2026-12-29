"use client";

import { type ReactNode, useId, useRef, useState } from "react";
import { Icon } from "./icons";

export interface Choice {
  value: string;
  label: string;
  detail?: string;
  /** Title above the first choice of each group. */
  group?: string;
  /** Said on the right in yellow, such as a key that is missing. */
  warning?: string;
  mark?: ReactNode;
}

interface Props {
  label: string;
  value: string;
  choices: Choice[];
  onChoose: (value: string) => void;
  /** What the closed button shows. */
  children: ReactNode;
  className?: string;
  width?: string;
}

/** A menu that opens above its button in the status bar. Arrows or the first letters mark, Enter chooses, Esc closes. */
export function PickMenu({ label, value, choices, onChoose, children, className = "", width = "w-72" }: Props) {
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const typed = useRef({ text: "", at: 0 });
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const now = Math.min(at, choices.length - 1);

  const mark = (i: number) => {
    setAt(i);
    menu.current?.querySelectorAll("[role=option]")[i]?.scrollIntoView({ block: "nearest" });
  };
  const choose = (i: number) => {
    menu.current?.hidePopover();
    const { value: next } = choices[i]!;
    if (next !== value) onChoose(next);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    // Esc closes only the menu: the page would also stop the answer being written.
    if (e.key === "Escape") return e.stopPropagation();
    const n = choices.length;
    const to = { ArrowDown: (now + 1) % n, ArrowUp: (now - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
    if (to !== undefined) mark(to);
    else if (e.key === "Enter" || (e.key === " " && !typed.current.text)) choose(now);
    else if (e.key === "Tab") menu.current?.hidePopover();
    else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const fresh = e.timeStamp - typed.current.at > 700;
      typed.current = { text: (fresh ? "" : typed.current.text) + e.key.toLowerCase(), at: e.timeStamp };
      const found = choices.findIndex((c) => c.label.toLowerCase().startsWith(typed.current.text));
      if (found >= 0) mark(found);
    } else return;
    e.preventDefault();
  };

  return (
    <>
      <button
        ref={button}
        popoverTarget={id}
        aria-label={`${label}: ${choices.find((c) => c.value === value)?.label ?? value}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        title={label}
        className={`group flex h-6 shrink-0 items-center gap-2 rounded-full px-2.5 transition-colors hover:bg-selected aria-expanded:bg-selected ${className}`}
      >
        {children}
        <Icon name="chevron" className={`size-3.5 text-dim transition-transform duration-150 ${open ? "rotate-180" : ""}`} />
      </button>
      <div
        ref={menu}
        id={id}
        popover="auto"
        role="listbox"
        tabIndex={-1}
        aria-label={label}
        aria-activedescendant={open ? `${id}-${now}` : undefined}
        onKeyDown={onKeyDown}
        onBeforeToggle={(e) => {
          if (e.newState !== "open") return;
          // The browser then focuses the menu as it opens: onToggle comes later, and keys typed at once would be lost.
          e.currentTarget.setAttribute("autofocus", "");
          // The bar scrolls sideways on a phone, so the menu is placed by hand, inside the window.
          const box = button.current!.getBoundingClientRect();
          e.currentTarget.style.bottom = `${innerHeight - box.top + 10}px`;
          e.currentTarget.style.left = `${Math.max(8, box.left)}px`;
          setAt(Math.max(0, choices.findIndex((c) => c.value === value)));
        }}
        onToggle={(e) => {
          const opened = e.newState === "open";
          setOpen(opened);
          if (!opened) return;
          const el = e.currentTarget;
          el.style.left = `${Math.max(8, Math.min(parseFloat(el.style.left), innerWidth - el.offsetWidth - 8))}px`;
        }}
        className={`fixed inset-auto m-0 max-h-[70dvh] max-w-[calc(100vw-1rem)] overflow-y-auto rounded-xl border border-line bg-panel p-1.5 text-[13px] whitespace-normal text-text shadow-2xl shadow-black/70 outline-none ${width}`}
      >
        {choices.map((c, i) => (
          <div key={c.value} role="presentation">
            {c.group && c.group !== choices[i - 1]?.group && <p className={`px-2.5 pb-1 text-xs font-bold tracking-wide text-dim ${i ? "mt-1.5 border-t border-line pt-2.5" : "pt-1"}`}>{c.group}</p>}
            <div id={`${id}-${i}`} role="option" aria-selected={c.value === value} onMouseMove={() => i !== now && setAt(i)} onClick={() => choose(i)} className={`flex cursor-pointer items-center gap-3 rounded-lg px-2.5 py-1.5 ${i === now ? "bg-selected" : ""}`}>
              {c.mark}
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline gap-3">
                  <span className={`font-bold ${c.value === value ? "text-accent" : "text-white"}`}>{c.label}</span>
                  {c.warning && <span className="ml-auto text-xs text-yellow">{c.warning}</span>}
                </span>
                {c.detail && <span className="block text-xs text-dim">{c.detail}</span>}
              </span>
              <Icon name="check" className={`size-3.5 text-accent ${c.value === value ? "" : "invisible"}`} />
            </div>
          </div>
        ))}
      </div>
    </>
  );
}

/** Three little bars, as many lit as the level. */
export function Level({ of, color }: { of: number; color: string }) {
  return (
    <span aria-hidden className="flex h-3 shrink-0 items-end gap-0.5">
      {[1, 2, 3].map((n) => (
        <span key={n} className={`w-[3px] rounded-full ${n <= of ? color : "bg-line"}`} style={{ height: `${n * 4}px` }} />
      ))}
    </span>
  );
}
