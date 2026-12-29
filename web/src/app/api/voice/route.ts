import { refuse } from "@/lib/engine-client";
import { voice } from "@/lib/voice-worker";

/** A minute of speech is under 3 MB in base64. */
const MAX = 6_000_000;

/** The voice mode: { op: "warm" }, { op: "stt", audio } or { op: "tts", text }. */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;
  const body = await request.text();
  if (body.length > MAX) return Response.json({ error: "Fala longa demais." }, { status: 413 });
  try {
    const { op, audio, text } = JSON.parse(body) as { op?: string; audio?: string; text?: string };
    if (op === "warm") return Response.json(await voice({ op }));
    if (op === "stt" && typeof audio === "string") return Response.json(await voice({ op, audio }));
    if (op === "tts" && typeof text === "string") return Response.json(await voice({ op, text: text.slice(0, 2000) }));
    return Response.json({ error: "Pedido de voz inválido." }, { status: 400 });
  } catch (error) {
    console.error("voice:", error);
    return Response.json({ error: (error as Error).message }, { status: 503 });
  }
}
