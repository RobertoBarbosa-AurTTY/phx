import "server-only";
import { mkdir, readdir, readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { applyChange, type Change, parseAgenda, printAgenda } from "./agenda";
import { fromPhx } from "./phx";
import type { Notes } from "./schedule";

let dir: Promise<string> | undefined;
/** The study folder phx uses (src/lib/study.ts). */
function studyDir(): Promise<string> {
  dir ??= fromPhx<string>(["lib/study.ts"], "m.studyDir()").catch((error) => {
    dir = undefined; // tried again next time
    throw error;
  });
  return dir;
}

/** Only a missing file is empty: any other failure must not look like an empty note. */
const read = (path: string) =>
  readFile(path, "utf8").catch((error: NodeJS.ErrnoException) => {
    if (error.code === "ENOENT") return "";
    throw error;
  });

export async function readNotes(): Promise<Notes> {
  const root = await studyDir();
  const names = await readdir(join(root, "aulas")).catch(() => []);
  const note = (file: string) => read(join(root, file));
  const [course, progress, reviews, errors, agenda, ...classes] = await Promise.all(["curriculo.md", "progresso.md", "revisao.md", "erros.md", "agenda.md", ...names.filter((n) => n.endsWith(".md")).map((n) => join("aulas", n))].map(note));
  return { course: course!, progress: progress!, reviews: reviews!, errors: errors!, agenda: agenda!, classes: classes.join("\n") };
}

let writing: Promise<unknown> = Promise.resolve();
/** Changes agenda.md: one change at a time, over what the file has now, and never half written. */
export function saveChange(change: Change): Promise<void> {
  const mine = writing.then(async () => {
    const root = await studyDir();
    const file = join(root, "agenda.md");
    const next = printAgenda(applyChange(parseAgenda(await read(file)), change));
    await mkdir(root, { recursive: true });
    const half = join(root, ".agenda.tmp");
    await writeFile(half, next);
    await rename(half, file);
  });
  writing = mine.catch(() => {});
  return mine;
}
