import { Readable } from "node:stream";
import { engine, refuse } from "@/lib/engine-client";

/** ?id= a picture sent in a message, or ?src= an image file an answer shows. */
export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    const res = await engine(`/image${new URL(request.url).search}`);
    if (res.statusCode !== 200) {
      res.resume();
      return new Response(null, { status: 404 });
    }
    return new Response(Readable.toWeb(res) as ReadableStream, {
      headers: { "content-type": res.headers["content-type"] ?? "application/octet-stream", "x-content-type-options": "nosniff", "content-security-policy": "sandbox", "cache-control": "private, max-age=60" },
    });
  } catch {
    return new Response(null, { status: 503 });
  }
}
