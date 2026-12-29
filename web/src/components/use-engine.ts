"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { type Ask, type EngineState, type Patch, applyPatch } from "@/lib/engine";

/** The live state of phx, and `ask`, which returns what went wrong (undefined = done). */
export function useEngine() {
  const [state, setState] = useState<EngineState>();
  /** Why there is no live state now. */
  const [down, setDown] = useState<string>();
  const client = useRef("");

  const ask = useCallback(async (what: Ask): Promise<string | undefined> => {
    try {
      const res = await fetch("/api/phx/ask", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(what) });
      if (res.ok) return undefined;
      return (await res.json().catch(() => ({}))).error ?? "phx could not do this.";
    } catch {
      return "The phx-web server did not answer.";
    }
  }, []);

  useEffect(() => {
    client.current = crypto.randomUUID();
    let source: EventSource;
    let again: ReturnType<typeof setTimeout>;
    // phx only notifies on the desktop while nobody is looking.
    const look = () => void ask({ do: "focus", client: client.current, on: document.hasFocus() && document.visibilityState === "visible" });
    const open = () => {
      source = new EventSource(`/api/phx/events?client=${client.current}`);
      let first = true;
      source.onmessage = (e) => {
        setDown(undefined);
        const patch = JSON.parse(e.data) as Patch;
        setState((old) => applyPatch(old, patch));
        if (first) look();
        first = false;
      };
      source.addEventListener("down", (e) => setDown(JSON.parse((e as MessageEvent).data)));
      source.onerror = () => {
        first = true;
        setDown((old) => old ?? "Reconnecting to phx…");
        if (source.readyState === EventSource.CLOSED) again = setTimeout(open, 3000);
      };
    };
    open();
    const events = ["focus", "blur"] as const;
    for (const e of events) window.addEventListener(e, look);
    document.addEventListener("visibilitychange", look);
    return () => {
      clearTimeout(again);
      source.close();
      for (const e of events) window.removeEventListener(e, look);
      document.removeEventListener("visibilitychange", look);
    };
  }, [ask]);

  return { state, down, ask };
}
