import { connection } from "next/server";
import { refuse } from "@/lib/engine-client";
import { readToc } from "@/lib/read-library";

/** The table of contents of a book. */
export async function GET(request: Request, { params }: { params: Promise<{ slug: string }> }) {
  await connection(); // read on every request, never at build time
  const no = refuse(request);
  if (no) return no;
  try {
    const toc = await readToc((await params).slug);
    return toc ? Response.json(toc) : Response.json({ error: "Este livro não está na biblioteca." }, { status: 404 });
  } catch (error) {
    console.error("library toc:", error);
    return Response.json({ error: "Não consegui ler o sumário." }, { status: 500 });
  }
}
