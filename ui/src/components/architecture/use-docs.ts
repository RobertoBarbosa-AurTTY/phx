import { useCallback, useEffect, useRef, useState } from "react";
import { type Doc, type FileName } from "@/lib/architecture";
import type { ProjectData, useProject } from "./use-project";

const WAIT = 700;
type Name = Doc["name"];
interface Draft {
  text: string;
  /** The version on disk it comes from. */
  seen: number;
  dirty: boolean;
  failed: boolean;
  save: (name: FileName, text: string, mtime: number) => Promise<number | undefined>;
}

/** The PRD, the SPEC and the CLAUDE.md of the project: they save by themselves, and never over what someone else wrote there. */
export function useDocs(data: ProjectData | undefined, save: ReturnType<typeof useProject>["save"], load: () => Promise<void>) {
  const drafts = useRef(new Map<string, Draft>());
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const saving = useRef<Promise<boolean>>(undefined);
  const [, redraw] = useState(0);
  const key = (name: Name) => `${name} ${data?.cwd}`;

  /** Saves what is waiting. False: something was not saved. */
  const flush = useCallback((): Promise<boolean> => {
    clearTimeout(timer.current);
    saving.current ??= (async () => {
      let all = true;
      for (const [id, draft] of drafts.current) {
        while (draft.dirty) {
          const { text } = draft;
          const saved = await draft.save(id.split(" ")[0] as Name, text, draft.seen);
          draft.failed = saved === undefined;
          if (saved === undefined) {
            all = false;
            break;
          }
          draft.seen = saved;
          draft.dirty = draft.text !== text;
        }
      }
      if (!all) void load(); // says whether it was the file that changed
      redraw((n) => n + 1);
      return all;
    })().finally(() => (saving.current = undefined));
    return saving.current;
  }, [load]);
  useEffect(() => () => void flush(), [flush]);

  const draftOf = (name: Name) => drafts.current.get(key(name));
  return {
    text: (name: Name) => {
      const [draft, file] = [draftOf(name), data?.files[name]];
      return draft && (draft.dirty || draft.seen >= (file?.mtime ?? 0)) ? draft.text : (file?.text ?? "");
    },
    edit: (name: Name, text: string) => {
      if (!data) return;
      const old = draftOf(name);
      const file = data.files[name];
      // Without changes of its own, a draft follows the file.
      const seen = old && (old.dirty || old.seen >= file.mtime) ? old.seen : file.mtime;
      if (old) Object.assign(old, { text, seen, dirty: true, save });
      else drafts.current.set(key(name), { text, seen, dirty: true, failed: false, save });
      redraw((n) => n + 1);
      clearTimeout(timer.current);
      timer.current = setTimeout(() => void flush(), WAIT);
    },
    /** Someone else changed the file while it was being written here. */
    clash: (name: Name) => {
      const draft = draftOf(name);
      return !!draft?.failed && draft.dirty && draft.seen !== data?.files[name].mtime;
    },
    settle: (name: Name, keep: "mine" | "theirs") => {
      const draft = draftOf(name);
      if (!draft || !data) return;
      if (keep === "theirs") drafts.current.delete(key(name));
      else Object.assign(draft, { seen: data.files[name].mtime, failed: false });
      redraw((n) => n + 1);
      if (keep === "mine") void flush();
    },
    flush,
  };
}
