import { listConversations } from "@/lib/conversations";
import { refuse } from "@/lib/engine-client";

export async function GET(request: Request) {
  const no = refuse(request);
  if (no) return no;
  try {
    return Response.json(await listConversations(new URL(request.url).searchParams.get("q")?.trim()));
  } catch (error) {
    console.error("conversations:", error);
    return Response.json({ error: "Could not read the conversations." }, { status: 500 });
  }
}
