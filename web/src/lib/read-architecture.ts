import "server-only";
import { existsSync } from "node:fs";
import { mkdir, readFile, rename, stat, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join, sep } from "node:path";
import { FILES, type FileName, type Files, GENERATED, parse, resolveTabPath, toMarkdown } from "./architecture";
import { engine } from "./engine-client";

/** The folder of a tab as phx shows it ("~/x"). Undefined when it is not a folder phx has open. */
export async function projectFolder(cwd: string): Promise<string | undefined> {
  const dir = resolveTabPath(cwd, homedir());
  if (!dir || !(await allowedFolder(dir))) return undefined; // only a folder phx has open may be read
  return (await stat(/* turbopackIgnore: true */ dir).catch(() => undefined))?.isDirectory() ? dir : undefined;
}

/** The absolute folders of the tabs phx has open, from the engine; empty if it cannot be reached. */
async function openFolders(): Promise<string[]> {
  try {
    const res = await engine("/read?what=folders");
    if (res.statusCode !== 200) {
      res.resume();
      return [];
    }
    const chunks: Buffer[] = [];
    for await (const c of res) chunks.push(c as Buffer);
    const list = JSON.parse(Buffer.concat(chunks).toString("utf8"));
    return Array.isArray(list) ? list.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/**
 * May a route read this folder? Yes for the user's own tree: home, ~/projetos, and the folder phx was
 * launched in (PHX_CWD) and anything under them — these are known from the environment, with no engine
 * call, so the common case never waits on one. A tab opened at runtime outside that tree is confirmed
 * against the open tabs as a fallback. Everything else — /etc, /root, another user's home — is refused.
 */
async function allowedFolder(dir: string): Promise<boolean> {
  const home = homedir();
  const roots = [home, join(home, "projetos"), process.env.PHX_CWD]
    .filter((r): r is string => !!r)
    .map((r) => resolveTabPath(r, home))
    .filter((r): r is string => !!r);
  if (roots.some((r) => dir === r || dir.startsWith(r + sep))) return true;
  return (await openFolders()).includes(dir); // an extra tab outside the tree above
}

const inDocs = (dir: string, file: string) => join(/* turbopackIgnore: true */ dir, "docs", file);
/** Screens made before 2026-12-27 are in telas.json, and stay there. */
const path = (dir: string, name: FileName) => (name === "screens" && !existsSync(inDocs(dir, FILES.screens)) && existsSync(inDocs(dir, "telas.json")) ? inDocs(dir, "telas.json") : inDocs(dir, FILES[name]));
const mtime = (file: string) => stat(file).then((s) => s.mtimeMs, () => 0);

export async function readFiles(dir: string): Promise<Files> {
  const read = async (name: FileName) => {
    const at = await mtime(path(dir, name));
    return [name, { text: at ? await readFile(path(dir, name), "utf8") : "", mtime: at }] as const;
  };
  return Object.fromEntries(await Promise.all((Object.keys(FILES) as FileName[]).map(read))) as Files;
}

/** Saves one, unless it changed on disk since it was read (the agent writes these files too). Returns the new mtime. */
export async function saveFile(dir: string, name: FileName, text: string, seen: number): Promise<number | undefined> {
  const file = path(dir, name);
  if ((await mtime(file)) !== seen) return undefined;
  await mkdir(join(/* turbopackIgnore: true */ dir, "docs"), { recursive: true });
  await replace(file, text);
  const doc = name === "architecture" ? parse(text).doc : undefined;
  if (doc) await replace(inDocs(dir, GENERATED), toMarkdown(doc));
  return mtime(file);
}
async function replace(file: string, text: string) {
  const draft = `${file}.${process.pid}.tmp`;
  await writeFile(draft, text);
  await rename(draft, file);
}

/** ~/projetos/<name>, made if it is not there. */
export async function newFolder(name: string): Promise<string | undefined> {
  const slug = name.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  if (!slug) return undefined;
  const dir = join(homedir(), "projetos", slug);
  await mkdir(dir, { recursive: true });
  return dir;
}
