import { Link } from "@/lib/router";
import { useCallback, useEffect, useRef, useState } from "react";
import { PageFrame } from "../page-frame";
import { useProject } from "../architecture/use-project";
import { useEngine } from "../use-engine";

/** The studio on docs/screens.json of the tab's folder: what is drawn is saved there, where the agent reads it. */
export function ProjectDesign() {
  const { state } = useEngine();
  const tab = state?.tab;
  const { data, error, load, save } = useProject(tab?.cwd, tab?.busy);
  const frame = useRef<HTMLIFrameElement>(null);
  /** The version the editor has. It only changes by what is drawn there, or by opening the file again. */
  const [opened, setOpened] = useState<{ cwd: string; text: string; mtime: number; turn: number }>();
  const mine = useRef(0);
  const next = useRef<string>(undefined);
  const saving = useRef(false);
  const [failed, setFailed] = useState(false);
  const file = data?.files.screens;

  const open = useCallback(() => {
    if (!data?.files.screens.text) return;
    const { text, mtime } = data.files.screens;
    mine.current = mtime;
    next.current = undefined;
    setOpened((old) => ({ cwd: data.cwd, text, mtime, turn: (old?.turn ?? 0) + 1 }));
  }, [data]);
  useEffect(() => {
    if (data && opened?.cwd !== data.cwd) open();
  }, [data, opened?.cwd, open]);

  useEffect(() => {
    // One at a time, always the last drawing: each save starts from the version the one before left.
    const flush = async () => {
      if (saving.current) return;
      saving.current = true;
      while (next.current !== undefined) {
        const text = next.current;
        next.current = undefined;
        const saved = await save("screens", text, mine.current);
        setFailed(saved === undefined);
        if (saved === undefined) {
          void load(); // says whether it was the file that changed
          break;
        }
        mine.current = saved;
      }
      saving.current = false;
    };
    const onMessage = (e: MessageEvent<{ m3e?: string; doc?: unknown }>) => {
      if (e.origin !== window.location.origin || e.source !== frame.current?.contentWindow || e.data?.m3e !== "doc") return;
      next.current = `${JSON.stringify(e.data.doc, null, 2)}\n`;
      void flush();
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [save, load]);

  const outdated = !!file && !!opened && opened.cwd === data?.cwd && file.mtime !== mine.current && !saving.current;
  return (
    <PageFrame
      current="/studio"
      tools={
        <Link href="/architecture" className="rounded border border-line px-3 py-1 whitespace-nowrap hover:bg-selected">
          ← architecture
        </Link>
      }
    >
      {(error || outdated || failed) && (
        <p role="alert" className="flex items-center gap-3 border-b border-line px-4 py-1.5 text-red">
          {outdated ? "The screens changed in the project." : error || "The last change was not saved. Move something to try again."}
          {outdated && (
            <button
              className="text-accent underline"
              onClick={() => {
                setFailed(false);
                open();
              }}
            >
              open the new version
            </button>
          )}
        </p>
      )}
      {opened ? (
        <iframe key={`${opened.cwd}:${opened.turn}`} ref={frame} src={`/m3/index.html?app#doc=${encodeURIComponent(opened.text)}`} title="studio" allow="clipboard-write" className="min-h-0 w-full flex-1 border-0" />
      ) : (
        <p role="status" className="m-auto text-dim">
          {data ? "This project has no screens yet. Ask for them on the architecture page, in a web app card." : "opening the screens…"}
        </p>
      )}
    </PageFrame>
  );
}
