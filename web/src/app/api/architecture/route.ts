import { homedir } from "node:os";
import { join } from "node:path";
import { refuse } from "@/lib/engine-client";
import { isFile } from "@/lib/architecture";
import { newFolder, projectFolder, readFiles, saveFile } from "@/lib/read-architecture";

const fail = (error: string, status: number) => Response.json({ error }, { status });
/** The folder with the guide and the checker the agent uses. */
const TOOLS = join(/* turbopackIgnore: true */ process.cwd(), "architecture");

export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  const dir = await projectFolder(new URL(request.url).searchParams.get("cwd") ?? "");
  if (!dir) return fail("This folder does not exist.", 404);
  try {
    return Response.json({ files: await readFiles(dir), dir, home: dir === homedir(), tools: TOOLS });
  } catch (error) {
    console.error("architecture:", error);
    return fail("Could not read the files of the project.", 500);
  }
}

export async function PUT(request: Request) {
  const no = refuse(request);
  if (no) return no;
  const body = await request.json().catch(() => null);
  if (!isFile(body?.name) || typeof body.text !== "string" || typeof body.mtime !== "number" || typeof body.cwd !== "string") return fail("Invalid request.", 400);
  const dir = await projectFolder(body.cwd);
  if (!dir) return fail("This folder does not exist.", 404);
  try {
    const mtime = await saveFile(dir, body.name, body.text, body.mtime);
    return mtime === undefined ? fail("The file changed on disk after you opened it.", 409) : Response.json({ mtime });
  } catch (error) {
    console.error("architecture:", error);
    return fail("Could not save.", 500);
  }
}

/** { name }: a new folder for a project. */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;
  const body = await request.json().catch(() => null);
  try {
    const dir = typeof body?.name === "string" ? await newFolder(body.name.slice(0, 60)) : undefined;
    return dir ? Response.json({ dir }) : fail("Give the project a name.", 400);
  } catch (error) {
    console.error("architecture:", error);
    return fail("Could not make the folder.", 500);
  }
}
