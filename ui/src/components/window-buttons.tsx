import type { MouseEvent } from "react";
import { windowControl } from "@/lib/api";
import { Icon } from "./icons";

/** Only on Windows phx opens without the bar of the system (`window.rs`). */
const OWN_BAR = navigator.userAgent.includes("Windows");

/** The empty part of the top bar moves the window; twice, it fills the screen or goes back. */
export function dragWindow(e: MouseEvent) {
  if (!OWN_BAR || e.button !== 0 || (e.target as Element).closest("a, button, input, select")) return;
  e.preventDefault();
  void windowControl(e.detail === 2 ? "maximize" : "drag");
}

const BUTTON = "flex h-full w-11 items-center justify-center text-dim hover:text-white";

export function WindowButtons() {
  if (!OWN_BAR) return null;
  return (
    <div className="-mr-2 ml-1 flex h-full shrink-0">
      <button type="button" aria-label="Minimize" onClick={() => void windowControl("minimize")} className={`${BUTTON} hover:bg-selected`}>
        <Icon name="minus" />
      </button>
      <button type="button" aria-label="Maximize or restore" onClick={() => void windowControl("maximize")} className={`${BUTTON} hover:bg-selected`}>
        <Icon name="stop" className="size-3" />
      </button>
      <button type="button" aria-label="Close" onClick={() => void windowControl("close")} className={`${BUTTON} hover:bg-red-600`}>
        <Icon name="close" />
      </button>
    </div>
  );
}
