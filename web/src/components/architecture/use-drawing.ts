"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { type Architecture, parse } from "@/lib/architecture";
import type { ProjectData, useProject } from "./use-project";

const WAIT = 500;
const KEEP = 100;
interface History {
  cwd: string;
  doc?: Architecture;
  past: Architecture[];
  future: Architecture[];
  /** Changes in a row with the same tag (letters typed in one field) undo together. */
  tag?: string;
}

/** The drawing being edited: undo, and saving by itself. What the agent writes comes in as one more change. */
export function useDrawing(data: ProjectData | undefined, save: ReturnType<typeof useProject>["save"], load: () => Promise<void>) {
  const [history, setHistory] = useState<History>();
  const [problems, setProblems] = useState<string[]>([]);
  const [unsaved, setUnsaved] = useState("");
  /** The version on disk that this drawing comes from. */
  const mine = useRef(0);
  const next = useRef<Architecture>(undefined);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const saving = useRef<Promise<boolean>>(undefined);
  const file = data?.files.architecture;

  const adopt = useCallback((from: ProjectData) => {
    const { text, mtime } = from.files.architecture;
    const read = text ? parse(text) : { doc: undefined, problems: [] };
    mine.current = mtime;
    next.current = undefined;
    clearTimeout(timer.current);
    setUnsaved("");
    setProblems(read.problems);
    setHistory((old) => ({ cwd: from.cwd, doc: read.doc, past: old?.cwd === from.cwd && old.doc ? [...old.past, old.doc].slice(-KEEP) : [], future: [] }));
  }, []);
  useEffect(() => {
    if (!data) return;
    const { mtime } = data.files.architecture;
    // An answer that left before the last save tells of an older file.
    const newer = mtime > mine.current || (mtime === 0 && mine.current !== 0);
    if (history?.cwd !== data.cwd || (newer && !next.current && !saving.current)) adopt(data);
  }, [data, history?.cwd, adopt]);

  /** Saves what is waiting, one at a time; `again`: this one, even when nothing is waiting. False: something was not saved. */
  const flush = useCallback((again?: Architecture): Promise<boolean> => {
    clearTimeout(timer.current);
    next.current ??= again;
    saving.current ??= (async () => {
      while (next.current) {
        const doc = next.current;
        const text = `${JSON.stringify(doc, null, 2)}\n`;
        const wrong = parse(text).problems[0];
        if (wrong) {
          setUnsaved(`Not saved: ${wrong}`);
          return false;
        }
        const saved = await save("architecture", text, mine.current);
        if (saved === undefined) {
          setUnsaved("The last change was not saved.");
          void load(); // says whether it was the file that changed
          return false;
        }
        mine.current = saved;
        if (next.current === doc) next.current = undefined;
        setUnsaved("");
      }
      return true;
    })().finally(() => (saving.current = undefined));
    return saving.current;
  }, [save, load]);
  useEffect(() => () => void flush(), [flush]);

  const put = useCallback(
    (doc: Architecture) => {
      next.current = doc;
      clearTimeout(timer.current);
      timer.current = setTimeout(() => void flush(), WAIT);
    },
    [flush],
  );
  const cwd = data?.cwd;
  const update = useCallback(
    (doc: Architecture, tag?: string) => {
      if (!cwd || doc === history?.doc) return;
      const past = !history?.doc ? [] : tag && tag === history.tag ? history.past : [...history.past, history.doc].slice(-KEEP);
      setHistory({ cwd, doc, past, future: [], tag });
      setProblems([]);
      put(doc);
    },
    [cwd, history, put],
  );
  const step = useCallback(
    (from: "past" | "future") => {
      const doc = history?.[from].at(-1);
      if (!history?.doc || !doc) return;
      const other = from === "past" ? "future" : "past";
      setHistory({ ...history, doc, [from]: history[from].slice(0, -1), [other]: [...history[other], history.doc], tag: undefined } as History);
      put(doc);
    },
    [history, put],
  );

  const current = history?.cwd === cwd ? history : undefined;
  return {
    doc: current?.doc,
    problems,
    unsaved,
    /** It changed on disk while something here was waiting to be saved. */
    outdated: !!unsaved && !!file && file.mtime !== mine.current,
    adopt: () => data && adopt(data),
    update,
    flush,
    undo: current?.past.length ? () => step("past") : undefined,
    redo: current?.future.length ? () => step("future") : undefined,
  };
}
