"use client";

import { useRouter } from "next/navigation";
import { type ReactNode, useEffect, useRef } from "react";
import type { PageHref } from "@/lib/pages";
import { TopBar } from "./top-bar";

/** A window open on this page. The pages left behind stay in the document, hidden. */
const openDialog = () => [...document.querySelectorAll("dialog[open]")].some((d) => d.checkVisibility());

/** A page besides the chat, under the top bar. Esc goes back to the chat; coming back to the window reads the data again. */
export function PageFrame({ current, tools, children }: { current: PageHref; tools?: ReactNode; children: ReactNode }) {
  const router = useRouter();
  const help = useRef<HTMLDialogElement>(null);
  const openHelp = () => {
    if (!help.current?.open) help.current?.showModal();
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F1") {
        e.preventDefault();
        openHelp();
      } else if (e.key === "Escape" && !e.defaultPrevented && !openDialog()) router.push("/"); // with a window open, Esc only closes it
    };
    const onFocus = () => router.refresh();
    window.addEventListener("keydown", onKey);
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("focus", onFocus);
    };
  }, [router]);
  return (
    <div className="flex h-full flex-col">
      <TopBar current={current} help={help} onHelp={openHelp}>
        {tools}
      </TopBar>
      {children}
    </div>
  );
}
