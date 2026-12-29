import { add, discard, dismiss, index, jobs, MAX_BYTES, Refused, stage } from "@/lib/add-books";
import { refuse } from "@/lib/engine-client";

/** The books being added and indexed. */
export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  return Response.json({ jobs: jobs() });
}

/** With ?name=, the body is a PDF to check. Without it, JSON saying what to do with one. */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    const name = new URL(request.url).searchParams.get("name");
    if (name !== null) {
      if (Number(request.headers.get("content-length")) > MAX_BYTES) throw new Refused("O PDF passa de 300 MB.");
      return Response.json(await stage(Buffer.from(await request.arrayBuffer()), name));
    }
    const body = (await request.json()) as { do?: string; id?: string; file?: string; title?: string; author?: string };
    if (body.do === "add") add(String(body.id), String(body.file), String(body.title ?? ""), String(body.author ?? ""));
    else if (body.do === "discard") discard(String(body.id));
    else if (body.do === "index") index();
    else if (body.do === "dismiss") dismiss(String(body.file));
    else throw new Refused("Pedido desconhecido.");
    return Response.json({ jobs: jobs() });
  } catch (error) {
    if (!(error instanceof Refused)) console.error("books:", error);
    return Response.json({ error: error instanceof Refused ? error.message : "Não consegui. Veja o log do phx-web." }, { status: error instanceof Refused ? 409 : 500 });
  }
}
