/** An agent of phx (phoenix-a/src/lib/agents.ts): a Markdown file whose text goes with the system prompt. */
export interface Agent {
  /** File name without .md; "" = phx's own style, which has no file. */
  id: string;
  name: string;
  description: string;
  model?: string;
  effort?: string;
  prompt: string;
  path: string;
  /** From the project's .phoenix-a/agents, not the global folder. */
  project: boolean;
}
export const DEFAULT_AGENT: Agent = { id: "", name: "Default", description: "Phoenix A's concise and economical style", prompt: "", path: "", project: false };
