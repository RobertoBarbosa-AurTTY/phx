import { type Agent, DEFAULT_AGENT } from "@/lib/agents";
import { fromEngine, refuse } from "@/lib/engine-client";

export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    return Response.json([DEFAULT_AGENT, ...(await fromEngine<Agent[]>("agents"))]);
  } catch (error) {
    console.error("agents:", error);
    return Response.json({ error: "Could not read the agents of phx." }, { status: 500 });
  }
}
