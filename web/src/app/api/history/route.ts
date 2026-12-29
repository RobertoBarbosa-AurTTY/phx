import { fromEngine, refuse } from "@/lib/engine-client";
import type { DayHistory } from "@/lib/history";

export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    return Response.json(await fromEngine<DayHistory>("history"));
  } catch (error) {
    console.error("history:", error);
    return Response.json({ error: "Could not read today's history from phx." }, { status: 500 });
  }
}
