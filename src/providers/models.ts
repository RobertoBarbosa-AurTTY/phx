/**
 * The models the picker (/model) offers. Each tab keeps its own choice; any other name
 * still works by typing it ("other…" in the picker, or /model <name>).
 */
import { accessSync, constants } from "node:fs";
import { delimiter, join } from "node:path";
import { deepseekKey } from "./deepseek.js";
import { sandbaseKey } from "./sandbase.js";

export interface ModelChoice {
  /** What /model receives. */
  id: string;
  label: string;
  /** Group header shown above the first model of each backend. */
  group: "Claude" | "Grok" | "DeepSeek" | "Free";
  detail: string;
}

/**
 * The orchestrator: Claude with the routing rule and the deepseek MCP, which hands work to DeepSeek.
 * Sonnet by default; Opus is chosen per tab when a task needs it, because it spends far more of the plan.
 */
export const ORCHESTRATOR = "orchestrator";
export const ORCHESTRATOR_OPUS = "orchestrator-opus";
export const isOrchestrator = (model: string | undefined) => model === ORCHESTRATOR || model === ORCHESTRATOR_OPUS;

/**
 * Only the orchestrator is offered (Sonnet or Opus); sonnet, opus, haiku, deepclaude-pro/flash and free still work typed
 * (/model <name>, /deepclaude pro|flash).
 */
export const MODEL_CHOICES: ModelChoice[] = [
  { id: ORCHESTRATOR, label: "DeepClaude", group: "Claude", detail: "Sonnet · DeepSeek helps from 70% of the week" },
  { id: ORCHESTRATOR_OPUS, label: "DeepClaude Opus", group: "Claude", detail: "the same with Opus · for hard tasks" },
  { id: "sonnet", label: "Sonnet", group: "Claude", detail: "plain Claude, never routed to DeepSeek" },
  { id: "opus", label: "Opus", group: "Claude", detail: "the most capable · uses more of the plan" },
  { id: "haiku", label: "Haiku", group: "Claude", detail: "fast and light" },
  { id: "grok", label: "Grok", group: "Grok", detail: "Grok 4.7 through the grok CLI" },
  { id: "grok:grok-4.7-build-fast", label: "Grok Fast", group: "Grok", detail: "grok-4.7-build-fast · quicker, lighter" },
  { id: "deepclaude-pro", label: "DeepSeek Pro", group: "DeepSeek", detail: "V4 Pro inside Claude Code" },
  { id: "deepclaude-flash", label: "DeepSeek Flash", group: "DeepSeek", detail: "Flash inside Claude Code · cheap and fast" },
  { id: "free", label: "DeepSeek free", group: "Free", detail: "SandBase · key A, then key B" },
];

/** Models a tab may run on: the picker's choices, any Claude name, paid DeepSeek and free SandBase models. */
export function isKnownModel(model: string | undefined): boolean {
  if (!model) return false;
  return MODEL_CHOICES.some((m) => m.id === model) || model.startsWith("grok:") || model.startsWith("grok-") || model.startsWith("claude-") || model.startsWith("free:") || model === "deepseek" || model.startsWith("deepseek-");
}

/** What `claude --model` receives for a Claude-backed tab. */
export const claudeModel = (model: string | undefined) =>
  model === ORCHESTRATOR ? "sonnet" : model === ORCHESTRATOR_OPUS ? "opus" : model;

/** Whether `cmd` is an executable in PATH. */
export function inPath(cmd: string): boolean {
  return (process.env.PATH ?? "").split(delimiter).some((dir) => {
    try {
      accessSync(join(dir, cmd), constants.X_OK);
      return true;
    } catch {
      return false;
    }
  });
}

/** Why a backend cannot be used right now (shown next to it); undefined = ready. */
export function unavailable(group: ModelChoice["group"]): string | undefined {
  switch (group) {
    case "Claude":
      return inPath("claude") ? undefined : "claude not installed";
    case "Grok":
      return inPath("grok") ? undefined : "grok not installed";
    case "DeepSeek":
      if (!inPath("claude")) return "needs claude installed";
      return deepseekKey() ? undefined : "no key: ⏎ asks for it";
    case "Free":
      if (!inPath("claude")) return "needs claude installed";
      return sandbaseKey() ? undefined : "no key: ⏎ asks for it";
  }
}
