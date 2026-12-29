import { Readable } from "node:stream";
import { engine, refuse } from "@/lib/engine-client";

/** Something the page wants done (type Ask in src/lib/engine.ts). */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    const res = await engine("/ask", { method: "POST", body: await request.text() });
    return new Response(Readable.toWeb(res) as ReadableStream, { status: res.statusCode, headers: { "content-type": "application/json" } });
  } catch (error) {
    console.error("engine:", error);
    return Response.json({ error: (error as Error).message }, { status: 503 });
  }
}
