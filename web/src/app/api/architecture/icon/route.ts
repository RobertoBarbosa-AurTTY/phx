import { readFile } from "node:fs/promises";
import { extname, join } from "node:path";
import { refuse } from "@/lib/engine-client";
import { ICON } from "@/lib/architecture";
import { iconFile } from "../../../../../architecture/icons";

const TYPES: Record<string, string> = { ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp", ".jpg": "image/jpeg", ".ico": "image/x-icon" };
const SCRIPT = join(/* turbopackIgnore: true */ process.cwd(), "architecture", "fetch_icons.py");

/** ?name=nextjs[&dark=1]: the logo of a brand, or a line icon. */
export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  const query = new URL(request.url).searchParams;
  const name = query.get("name") ?? "";
  if (!ICON.test(name)) return new Response(null, { status: 400 });
  const file = (await iconFile(SCRIPT, name, query.has("dark"))) ?? (await iconFile(SCRIPT, "lucide/box"));
  const type = file && TYPES[extname(file)];
  if (!file || !type) return new Response(null, { status: 404 });
  // The file came from the web: opened on its own, it may run nothing.
  return new Response(await readFile(/* turbopackIgnore: true */ file), {
    headers: { "content-type": type, "cache-control": "private, max-age=86400", "content-security-policy": "default-src 'none'; style-src 'unsafe-inline'; sandbox", "x-content-type-options": "nosniff" },
  });
}
