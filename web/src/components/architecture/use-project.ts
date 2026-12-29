"use client";

import { useCallback, useEffect, useState } from "react";
import type { FileName, Files } from "@/lib/architecture";

export interface ProjectData {
  cwd: string;
  files: Files;
  /** The folder in full, and whether it is the user's home, where no project should be made. */
  dir: string;
  home: boolean;
  tools: string;
}

/** The architecture and the screens of a folder. Read again when `changed` changes and when the window comes back: the agent writes them. */
export function useProject(cwd: string | undefined, changed?: unknown) {
  const [loaded, setLoaded] = useState<ProjectData>();
  const [error, setError] = useState("");
  const load = useCallback(async () => {
    if (!cwd) return;
    try {
      const res = await fetch(`/api/architecture?cwd=${encodeURIComponent(cwd)}`);
      const body = await res.json();
      if (!res.ok) return setError(body.error);
      setLoaded({ cwd, ...body });
      setError("");
    } catch {
      setError("The phx-web server did not answer.");
    }
  }, [cwd]);
  useEffect(() => {
    void load();
  }, [load, changed]);
  useEffect(() => {
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);

  /** Saves over the version `mtime`; returns the new one, or undefined with `error` set. */
  const save = useCallback(
    async (name: FileName, text: string, mtime: number): Promise<number | undefined> => {
      try {
        const res = await fetch("/api/architecture", { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify({ cwd, name, text, mtime }) });
        const body = await res.json();
        if (!res.ok) return void setError(body.error);
        setLoaded((old) => old && old.cwd === cwd ? { ...old, files: { ...old.files, [name]: { text, mtime: body.mtime } } } : old);
        setError("");
        return body.mtime;
      } catch {
        setError("The phx-web server did not answer.");
      }
    },
    [cwd],
  );
  return { data: loaded?.cwd === cwd ? loaded : undefined, error, load, save };
}
