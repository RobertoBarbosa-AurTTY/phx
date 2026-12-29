import { connection } from "next/server";
import { refuse } from "@/lib/engine-client";
import { readContext } from "@/lib/read-context";
import { readGraph } from "@/lib/read-graph";
import { readMemory } from "@/lib/read-memory";

const MAPS = {
  knowledge: { read: readGraph, error: "Não consegui montar o mapa dos livros." },
  memory: { read: readMemory, error: "Não consegui ler as memórias." },
  context: { read: readContext, error: "Não consegui ler a última conversa." },
};

/** ?map=knowledge (the default), memory or context. */
export async function GET(request: Request) {
  await connection(); // read on every request, never at build time
  const no = refuse(request); // memories and parts of conversations
  if (no) return no;
  const name = new URL(request.url).searchParams.get("map") ?? "knowledge";
  if (!Object.hasOwn(MAPS, name)) return Response.json({ error: "Este mapa não existe." }, { status: 404 });
  const map = MAPS[name as keyof typeof MAPS];
  try {
    return Response.json(await map.read());
  } catch (error) {
    console.error(`graph ${name}:`, error);
    return Response.json({ error: map.error }, { status: 500 });
  }
}
