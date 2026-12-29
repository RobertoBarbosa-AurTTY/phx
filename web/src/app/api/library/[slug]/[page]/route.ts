import { connection } from "next/server";
import { refuse } from "@/lib/engine-client";
import { drawPage, readText } from "@/lib/read-library";

/** A page: its image (?size=page or cover) or, without a size, its text. */
export async function GET(request: Request, { params }: { params: Promise<{ slug: string; page: string }> }) {
  await connection(); // read on every request, never at build time
  const no = refuse(request);
  if (no) return no;
  const { slug, page } = await params;
  const size = new URL(request.url).searchParams.get("size");
  try {
    if (size) {
      const image = await drawPage(slug, Number(page), size === "cover" ? "cover" : "page");
      // The address has the version of the file, so the browser may keep it.
      if (image) return new Response(new Uint8Array(image), { headers: { "Content-Type": "image/webp", "Cache-Control": "private, max-age=31536000, immutable" } });
    } else {
      const text = await readText(slug, Number(page));
      if (text !== undefined) return Response.json({ text });
    }
    return Response.json({ error: "Esta página não está na biblioteca." }, { status: 404 });
  } catch (error) {
    console.error("library page:", error);
    return Response.json({ error: "Não consegui abrir a página." }, { status: 500 });
  }
}
