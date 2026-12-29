import { connection } from "next/server";
import { refuse } from "@/lib/engine-client";
import { searchMeaning, searchWords } from "@/lib/read-library";

/** ?q=…&mode=words|meaning, and &book=<slug> to stay inside one. */
export async function GET(request: Request) {
  await connection(); // read on every request, never at build time
  const no = refuse(request);
  if (no) return no;
  const params = new URL(request.url).searchParams;
  const query = (params.get("q") ?? "").trim().slice(0, 300);
  const book = params.get("book") || undefined;
  if (!query) return Response.json([]);
  try {
    return Response.json(params.get("mode") === "meaning" ? await searchMeaning(query, book, request.signal) : await searchWords(query, book));
  } catch (error) {
    if (request.signal.aborted) return new Response(null, { status: 499 });
    console.error("library search:", error);
    return Response.json({ error: "A busca falhou." }, { status: 500 });
  }
}
