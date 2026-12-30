import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "@/lib/api";
import { type Ask, type EngineState, applyPatch } from "@/lib/engine";

/** The live state of phx, and `ask`, which returns what went wrong (undefined = done). */
export function useEngine() {
  const [state, setState] = useState<EngineState>();
  /** Why there is no live state. */
  const [down, setDown] = useState<string>();
  const client = useRef("");

  const ask = useCallback(
    (what: Ask): Promise<string | undefined> =>
      api.ask(what).then(
        () => undefined,
        (e) => api.messageOf(e),
      ),
    [],
  );

  useEffect(() => {
    const id = crypto.randomUUID();
    client.current = id;
    let gone = false;
    // phx only notifies on the desktop while nobody is looking.
    const look = () => void ask({ do: "focus", client: id, on: document.hasFocus() && document.visibilityState === "visible" });
    api
      .connect(id, (patch) => {
        if (!gone) setState((old) => applyPatch(old, patch));
      })
      .then(look, (e) => setDown(api.messageOf(e)));
    const events = ["focus", "blur"] as const;
    for (const e of events) window.addEventListener(e, look);
    document.addEventListener("visibilitychange", look);
    return () => {
      gone = true;
      void api.leave(id);
      for (const e of events) window.removeEventListener(e, look);
      document.removeEventListener("visibilitychange", look);
    };
  }, [ask]);

  return { state, down, ask };
}
