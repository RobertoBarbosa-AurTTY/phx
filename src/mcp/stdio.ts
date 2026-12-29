/** The part every small MCP server of phx shares: newline-delimited JSON-RPC over stdio, with tools only. */
import readline from "node:readline";

export interface Tool {
  name: string;
  description: string;
  inputSchema: object;
}

/** Serves `tools` until stdin closes. What `call` returns is the answer; what it throws reaches the model as an error. */
export function serveTools(name: string, tools: Tool[], call: (tool: string, args: Record<string, unknown>) => Promise<string>): void {
  const send = (msg: object) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...msg }) + "\n");

  readline.createInterface({ input: process.stdin }).on("line", async (raw) => {
    let msg: { id?: number | string; method?: string; params?: any };
    try {
      msg = JSON.parse(raw);
    } catch {
      return;
    }
    const { id, method, params } = msg;
    if (id === undefined) return; // notifications need no answer
    switch (method) {
      case "initialize":
        return send({ id, result: { protocolVersion: params?.protocolVersion ?? "2025-06-18", capabilities: { tools: {} }, serverInfo: { name, version: "0.1.0" } } });
      case "ping":
        return send({ id, result: {} });
      case "tools/list":
        return send({ id, result: { tools } });
      case "tools/call":
        try {
          return send({ id, result: { content: [{ type: "text", text: await call(params?.name, params?.arguments ?? {}) }] } });
        } catch (err) {
          return send({ id, result: { content: [{ type: "text", text: (err as Error).message }], isError: true } });
        }
      default:
        return send({ id, error: { code: -32601, message: `method not supported: ${method}` } });
    }
  });
}
