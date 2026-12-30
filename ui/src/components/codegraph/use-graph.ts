import { useCallback, useEffect, useRef, useState } from "react";
import { codeGraph, messageOf } from "@/lib/api";
import type { Index } from "@/lib/codegraph";

/** The graph of a folder. Read again when `changed` changes and when the window comes back; only what changed is parsed. */
export function useGraph(cwd: string, changed: unknown) {
  const [index, setIndex] = useState<Index>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const last = useRef(0);
  const load = useCallback(async () => {
    const mine = ++last.current;
    setBusy(true);
    try {
      const read = await codeGraph(cwd);
      if (mine !== last.current) return;
      setIndex(read);
      setError("");
    } catch (e) {
      if (mine === last.current) setError(messageOf(e));
    }
    if (mine === last.current) setBusy(false);
  }, [cwd]);
  useEffect(() => {
    void load();
  }, [load, changed]);
  useEffect(() => {
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);
  return { index, error, busy, load };
}
