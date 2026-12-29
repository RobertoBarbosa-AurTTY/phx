import { connection } from "next/server";
import { refuse } from "@/lib/engine-client";
import { fromPhx } from "@/lib/phx";
import type { Usage } from "@/lib/usage";

export async function GET(request: Request) {
  await connection(); // read on every request, never at build time
  const no = refuse(request);
  if (no) return no;
  try {
    return Response.json(await fromPhx<Usage>(["lib/dashboard.ts"], "m.dashboardToday()"));
  } catch (error) {
    console.error("usage:", error);
    return Response.json({ error: "Could not read today's usage from phx." }, { status: 500 });
  }
}
