import { useEffect, useRef, useState } from "react";
import { codeSource, messageOf } from "@/lib/api";
import { EscClose } from "../esc-close";

/** The text of a file, on the line asked for. Only to read. */
export function Source({ cwd, path, line, onClose }: { cwd: string; path: string; line?: number; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  const [text, setText] = useState<string>();
  const [error, setError] = useState("");
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
    let gone = false;
    codeSource(cwd, path).then((t) => gone || setText(t), (e) => gone || setError(messageOf(e)));
    return () => {
      gone = true;
    };
  }, [cwd, path]);
  useEffect(() => {
    box.current?.querySelector("[data-here]")?.scrollIntoView({ block: "center" });
  }, [text]);
  return (
    <dialog ref={box} aria-label={path} onClose={onClose} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()} className="m-auto h-[85vh] w-[min(70rem,94vw)] rounded-lg border border-line bg-panel text-text backdrop:bg-black/60">
      <div className="flex h-full flex-col">
        <header className="flex items-center justify-between border-b border-line px-4 py-2">
          <h2 className="truncate font-bold text-white">
            {path}
            {line ? <span className="text-dim">:{line}</span> : null}
          </h2>
          <EscClose />
        </header>
        <pre className="min-h-0 flex-1 overflow-auto bg-bg py-3 text-xs leading-5">
          {error ? (
            <span className="px-4 text-red">{error}</span>
          ) : (
            text?.split("\n").map((t, i) => (
              <div key={i} data-here={i + 1 === line || undefined} className="w-max min-w-full pr-4 data-[here]:bg-selected">
                <span aria-hidden className="mr-4 inline-block w-14 text-right text-dim select-none">{i + 1}</span>
                {t}
              </div>
            ))
          )}
        </pre>
      </div>
    </dialog>
  );
}
