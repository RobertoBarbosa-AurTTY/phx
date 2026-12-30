import { useCallback, useEffect, useState } from "react";
import { messageOf, type Project, project, saveProject } from "@/lib/api";
import { type FileName, parse, toMarkdown } from "@/lib/architecture";

export interface ProjectData extends Project {
  cwd: string;
}

/** The architecture and the screens of a folder. Read again when `changed` changes and when the window comes back: the agent writes them. */
export function useProject(cwd: string | undefined, changed?: unknown) {
  const [loaded, setLoaded] = useState<ProjectData>();
  const [error, setError] = useState("");
  const load = useCallback(async () => {
    if (!cwd) return;
    try {
      setLoaded({ cwd, ...(await project(cwd)) });
      setError("");
    } catch (e) {
      setError(messageOf(e));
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
      if (!cwd) return;
      try {
        // The text the agents read is made from the drawing, and saved with it.
        const doc = name === "architecture" ? parse(text).doc : undefined;
        const saved = await saveProject(cwd, name, text, mtime, doc && toMarkdown(doc));
        setLoaded((old) => (old && old.cwd === cwd ? { ...old, files: { ...old.files, [name]: { text, mtime: saved } } } : old));
        setError("");
        return saved;
      } catch (e) {
        setError(messageOf(e));
      }
    },
    [cwd],
  );
  return { data: loaded?.cwd === cwd ? loaded : undefined, error, load, save };
}
