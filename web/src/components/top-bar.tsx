"use client";

import Link from "next/link";
import type { ReactNode, RefObject } from "react";
import { SHORTCUTS } from "@/lib/commands";
import { PAGES, type PageHref } from "@/lib/pages";
import { Icon } from "./icons";

interface Props {
  current: PageHref;
  /** The dialog of shortcuts: the page opens and closes it. */
  help: RefObject<HTMLDialogElement | null>;
  onHelp: () => void;
  /** Buttons of this page only. They sit on the right, so the tabs never move between pages. */
  children?: ReactNode;
}

/** The top bar, the same on every page: the quick access on the left, the help on the right. */
export function TopBar({ current, help, onHelp, children }: Props) {
  return (
    <>
      <header className="flex h-11 shrink-0 items-center gap-1 border-b border-line px-2">
        <nav aria-label="Phoenix A" className="flex h-full items-center">
          <Link href="/" className="px-2 font-bold whitespace-nowrap text-accent">
            ✱ <span className="max-sm:sr-only">Phoenix A</span>
          </Link>
          {PAGES.map(({ href, name }) => (
            <Link key={href} href={href} aria-current={href === current ? "page" : undefined} className="group flex h-full items-center border-b-2 border-transparent px-3 text-dim hover:text-text aria-[current=page]:border-accent aria-[current=page]:text-white">
              {/* The bold name holds the width, so the tabs stay still when the current one changes. */}
              <span className="grid">
                <span aria-hidden className="invisible col-start-1 row-start-1 font-bold">
                  {name}
                </span>
                <span className="col-start-1 row-start-1 text-center group-aria-[current=page]:font-bold">{name}</span>
              </span>
            </Link>
          ))}
        </nav>
        <div className="ml-auto flex items-center gap-1">
          {children}
          <button onClick={onHelp} className="group flex items-center gap-1.5 rounded px-2 py-1 text-dim hover:bg-selected hover:text-text">
            <Icon name="help" glow="blue" /> <span className="max-sm:sr-only">F1 help</span>
          </button>
        </div>
      </header>
      <dialog ref={help} aria-labelledby="help-title" onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()} className="m-auto w-[min(34rem,92vw)] rounded-lg border border-line bg-panel text-text backdrop:bg-black/60">
        <div className="p-5">
          <h2 id="help-title" className="font-bold text-white">
            Keyboard shortcuts
          </h2>
          <dl className="mt-4 grid grid-cols-[8rem_1fr] gap-y-2">
            {SHORTCUTS.map(([key, what]) => (
              <div key={key} className="contents">
                <dt className="font-bold text-accent">{key}</dt>
                <dd>{what}</dd>
              </div>
            ))}
          </dl>
          <form method="dialog" className="mt-5 text-right">
            <button className="rounded bg-selected px-3 py-1.5 font-bold hover:bg-line">Close</button>
          </form>
        </div>
      </dialog>
    </>
  );
}
