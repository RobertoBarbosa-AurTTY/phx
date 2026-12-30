import { push } from "@/lib/router";
import { type ReactNode, useEffect, useRef } from "react";
import type { PageHref } from "@/lib/pages";
import { TopBar } from "./top-bar";

/** A window open on this page. The pages left behind stay in the document, hidden. */
const openDialog = () => [...document.querySelectorAll("dialog[open]")].some((d) => d.checkVisibility());

/** A page besides the chat, under the top bar. Esc goes back to the chat. */
export function PageFrame({ current, tools, children }: { current: PageHref; tools?: ReactNode; children: ReactNode }) {
  const help = useRef<HTMLDialogElement>(null);
  const openHelp = () => {
    if (!help.current?.open) help.current?.showModal();
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F1") {
        e.preventDefault();
        openHelp();
      } else if (e.key === "Escape" && !e.defaultPrevented && !openDialog()) push("/"); // with a window open, Esc only closes it
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, []);
  return (
    <div className="flex h-full flex-col">
      <TopBar current={current} help={help}>
        {tools}
      </TopBar>
      {children}
    </div>
  );
}
