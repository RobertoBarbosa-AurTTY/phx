import { useEffect, useRef, useState } from "react";
import type { AgentEvents } from "@/lib/agentops";
import { agentEvents, messageOf } from "@/lib/api";

/** What agents did, read again when `count` changes: one reading at a time, and the last change is never missed. */
export function useAgentEvents(count: number | undefined) {
  const [seen, setSeen] = useState<AgentEvents>();
  const [error, setError] = useState("");
  const work = useRef({ reading: false, again: false });
  useEffect(() => {
    if (count === undefined) return;
    const w = work.current;
    const read = async () => {
      if (w.reading) return void (w.again = true);
      w.reading = true;
      do {
        w.again = false;
        try {
          setSeen(await agentEvents());
          setError("");
        } catch (e) {
          setError(messageOf(e));
        }
      } while (w.again);
      w.reading = false;
    };
    void read();
    // A file of an agent may have changed meanwhile.
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [count]);
  return { seen, error };
}
