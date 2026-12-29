import { refuse } from "@/lib/engine-client";
import { type HttpRequest, type Scope, reflects, send } from "@/lib/repeater";

const fail = (error: string, status: number) => Response.json({ error }, { status });

/**
 * Sends one Repeater request from the server (never the browser), so the scope lock is enforced where
 * it cannot be bypassed. v1: loopback only — you test a local copy. Non-loopback targets come later,
 * behind an explicit, authorized scope.
 */
export async function POST(request: Request) {
  const no = refuse(request);
  if (no) return no;

  const body = (await request.json().catch(() => null)) as Partial<HttpRequest> & { payload?: string };
  if (typeof body?.url !== "string" || typeof body.method !== "string") return fail("Invalid request.", 400);
  const scope: Scope = { targets: [], authorized: false };

  try {
    const res = await send({ method: body.method, url: body.url, headers: body.headers ?? {}, body: body.body }, scope);
    const reflection = typeof body.payload === "string" && body.payload ? reflects(body.payload, res.body) : undefined;
    return Response.json({ res, reflection });
  } catch (error) {
    const message = error instanceof Error ? error.message : "Could not send the request.";
    // An out-of-scope refusal is expected input, not a server error: 422 with the reason.
    return fail(message, /Out of scope/.test(message) ? 422 : 502);
  }
}
