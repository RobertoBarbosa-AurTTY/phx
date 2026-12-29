import { Readable } from "node:stream";
import { engine, refuse } from "@/lib/engine-client";

const HEADERS = { "content-type": "text/event-stream", "cache-control": "no-cache, no-transform" };

/** The live state of phx, as patches (src/lib/engine.ts). */
export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  const client = new URL(request.url).searchParams.get("client") ?? "";
  try {
    const res = await engine(`/events?${new URLSearchParams({ client })}`, { signal: request.signal });
    res.on("error", () => {}); // the page left
    return new Response(Readable.toWeb(res) as ReadableStream, { headers: HEADERS });
  } catch (error) {
    if (request.signal.aborted) return new Response(null, { status: 499 });
    console.error("engine:", error);
    // As an event, so the browser keeps trying.
    return new Response(`retry: 4000\nevent: down\ndata: ${JSON.stringify((error as Error).message)}\n\n`, { headers: HEADERS });
  }
}
