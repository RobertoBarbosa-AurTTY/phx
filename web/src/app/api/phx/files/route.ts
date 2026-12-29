import { Readable } from "node:stream";
import { engine, refuse } from "@/lib/engine-client";

/** Files of the tab's folder, for the "@" menu. */
export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    const q = new URL(request.url).searchParams.get("q") ?? "";
    const res = await engine(`/files?${new URLSearchParams({ q })}`);
    return new Response(Readable.toWeb(res) as ReadableStream, { headers: { "content-type": "application/json" } });
  } catch (error) {
    console.error("files:", error);
    return Response.json([], { status: 503 });
  }
}
