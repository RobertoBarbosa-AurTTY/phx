"use client";

import { useRouter } from "next/navigation";
import { type FormEvent, type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import type { Job, Staged } from "@/lib/add-books";

const field = "w-full min-w-0 rounded border border-line bg-bg px-2 py-1 text-text";

async function api<T>(body?: BodyInit, query = ""): Promise<T> {
  const res = await fetch(`/api/library/books${query}`, body === undefined ? undefined : { method: "POST", body });
  const data = (await res.json()) as T & { error?: string };
  if (!res.ok) throw new Error(data.error ?? "O phx-web não respondeu.");
  return data;
}

/** The shelf, which takes a PDF dropped on it, with the books being added and indexed above it. */
export function AddBooks({ children }: { children: ReactNode }) {
  const router = useRouter();
  const [jobs, setJobs] = useState<Job[]>([]);
  const [staged, setStaged] = useState<Staged>();
  const [status, setStatus] = useState("");
  const [over, setOver] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const finished = useRef("");

  const fail = (e: unknown) => setStatus(e instanceof Error ? e.message : String(e));
  const refresh = useCallback(() => api<{ jobs: Job[] }>().then(({ jobs }) => setJobs(jobs), fail), []);
  const busy = jobs.some((j) => j.state === "waiting" || j.state === "indexing");

  useEffect(() => void refresh(), [refresh]);
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(refresh, 2000);
    return () => clearInterval(timer);
  }, [busy, refresh]);
  // A book that finished is on the shelf now: read the page again.
  useEffect(() => {
    const done = jobs.filter((j) => j.state === "done").map((j) => j.file).join();
    if (done !== finished.current) router.refresh();
    finished.current = done;
  }, [jobs, router]);

  async function send(file?: File) {
    if (!file || staged) return;
    setStatus("lendo o PDF…");
    try {
      setStaged(await api<Staged>(file, `?${new URLSearchParams({ name: file.name })}`));
      setStatus("");
    } catch (e) {
      fail(e);
    }
  }
  const tell = (body: object) => api<{ jobs: Job[] }>(JSON.stringify(body)).then(({ jobs }) => setJobs(jobs), fail);

  async function confirm(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const { id, file } = staged!;
    await tell({ do: "add", id, file, title: form.get("title"), author: form.get("author") });
    setStaged(undefined);
  }
  function cancel() {
    void tell({ do: "discard", id: staged!.id });
    setStaged(undefined);
  }

  return (
    <div
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        void send(e.dataTransfer.files[0]);
      }}
      className={`rounded-lg ${over ? "outline-2 outline-offset-4 outline-accent outline-dashed" : ""}`}
    >
      <div className="mt-3 flex flex-wrap items-center gap-3">
        <button onClick={() => picker.current?.click()} disabled={!!staged} className="rounded bg-accent px-3 py-1 font-bold text-bg disabled:opacity-40">
          + adicionar livro
        </button>
        <span className="text-xs text-dim">ou arraste um PDF para cá</span>
        <input ref={picker} type="file" accept="application/pdf,.pdf" hidden onChange={(e) => { void send(e.target.files?.[0]); e.target.value = ""; }} />
        <span role="status" className="text-xs text-yellow">{status}</span>
      </div>

      {staged && (
        <form onSubmit={confirm} className="mt-3 grid max-w-2xl grid-cols-[4rem_1fr] items-center gap-2 rounded-lg border border-line bg-panel p-3">
          <label htmlFor="book-title" className="text-dim">título</label>
          <input id="book-title" name="title" defaultValue={staged.title} required autoFocus className={field} />
          <label htmlFor="book-author" className="text-dim">autor</label>
          <input id="book-author" name="author" defaultValue={staged.author} className={field} />
          <span className="col-span-2 text-xs text-dim">
            {staged.pages} páginas · será salvo como library/{staged.file}
          </span>
          <div className="col-span-2 flex justify-end gap-2">
            <button type="button" onClick={cancel} className="rounded px-3 py-1 text-dim hover:bg-selected">cancelar</button>
            <button className="rounded bg-accent px-3 py-1 font-bold text-bg">adicionar e indexar</button>
          </div>
        </form>
      )}

      {!!jobs.length && (
        <ul className="mt-3 flex max-w-2xl flex-col gap-2">
          {jobs.map((job) => {
            const part = job.total ? job.done! / job.total : 0;
            return (
              <li key={job.file} className="rounded-lg border border-line bg-panel px-3 py-2">
                <div className="flex items-center gap-2">
                  <span className="min-w-0 flex-1 truncate font-bold text-white">{job.title}</span>
                  <span className={`text-xs ${job.state === "error" ? "text-red" : "text-dim"}`}>
                    {{ pending: "não indexado", waiting: "na fila", indexing: job.total ? `indexando ${Math.floor(part * 100)}%` : "lendo as páginas…", done: "pronto", error: "erro" }[job.state]}
                  </span>
                  {(job.state === "pending" || job.state === "error") && (
                    <button onClick={() => void tell({ do: "index" })} className="text-xs text-accent hover:underline">indexar</button>
                  )}
                  {(job.state === "done" || job.state === "error") && (
                    <button onClick={() => void tell({ do: "dismiss", file: job.file })} aria-label="tirar da lista" className="px-1 text-dim hover:text-text">×</button>
                  )}
                </div>
                {job.state === "indexing" && <progress value={part} className="mt-1 h-1 w-full accent-accent" />}
                {job.message && <p className="text-xs text-yellow">{job.message}</p>}
              </li>
            );
          })}
        </ul>
      )}
      {children}
    </div>
  );
}
