import { useCallback, useEffect, useState } from "react";
import { books } from "@/lib/api";
import type { Book } from "@/lib/library";
import { MemoryPanel } from "./learning/panel";
import { Library } from "./library/library";
import { Views } from "./library/views";
import { PageFrame } from "./page-frame";

export function MemoryPage() {
  const [list, setList] = useState<Book[]>();
  const [error, setError] = useState("");
  const load = useCallback(() => {
    books().then(
      // The same list keeps the open book as it is.
      (now) => (setError(""), setList((old) => (JSON.stringify(old) === JSON.stringify(now) ? old : now))),
      (e) => setError(String(e)),
    );
  }, []);
  // A book may be indexed outside: read again on coming back to the window.
  useEffect(() => {
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);
  const waiting = (
    <p role={error ? "alert" : "status"} className={`m-auto ${error ? "text-red" : "text-dim"}`}>
      {error || "abrindo a biblioteca…"}
    </p>
  );
  return (
    <PageFrame current="/memory">
      <Views map={<MemoryPanel />} library={list ? <Library books={list} onIndexed={load} /> : waiting} />
    </PageFrame>
  );
}
