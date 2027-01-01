import type { ReactNode } from "react";
import type { Execution, Look, Role } from "@/lib/agentops";
import { elapsed } from "@/lib/format";
import { Icon } from "../icons";

const LOOK: Record<Look, readonly [Parameters<typeof Icon>[0]["name"], string, string]> = {
  running: ["loading", "animate-spin text-blue motion-reduce:animate-none", "running"],
  pending: ["minus", "text-dim", "pending"],
  blocked: ["minus", "text-yellow", "blocked"],
  timeout: ["close", "text-red", "out of time"],
  waiting: ["minus", "text-yellow", "waiting"],
  quiet: ["warning", "text-yellow", "quiet"],
  ok: ["done", "text-green", "completed"],
  idle: ["minus", "text-dim", "idle"],
  off: ["minus", "text-dim", "off"],
  deepseek: ["minus", "text-dim", "in DeepSeek chats"],
  unconnected: ["warning", "text-dim", "cannot run"],
  error: ["close", "text-red", "failed"],
  stopped: ["minus", "text-dim", "stopped"],
  lost: ["warning", "text-dim", "not followed"],
  resumable: ["pause", "text-accent", "resumable"],
};
export const wordOf = (look: Look) => LOOK[look][2];
export function State({ look, children }: { look: Look; children?: ReactNode }) {
  const [icon, color, word] = LOOK[look];
  return (
    <span className="inline-flex max-w-full min-w-0 items-center gap-1.5">
      <Icon name={icon} className={`size-3.5 shrink-0 ${color}`} />
      <span className="truncate">{children ?? word}</span>
    </span>
  );
}

/** Not known for one that is not followed: it has a beginning and no end. */
export const lasted = (a: Execution, now: number) => (a.status === "lost" || (!a.endedAt && !now) ? "–" : elapsed((a.endedAt ?? now) - a.startedAt));
export const clock = (at: number) => new Date(at).toLocaleTimeString("en-GB");

/** Why one that is not off may not work. */
export const WHY: Partial<Record<Role["standing"], string>> = {
  deepseek: "It works when the conversation is with DeepSeek: there every agent uses the model of the conversation, and is paid per use. In a conversation with Claude it is not offered.",
  unconnected: "No agent runs on this model. Choose one of Claude or of DeepSeek.",
};
export const SIDE = "w-[380px] shrink-0 overflow-y-auto border-l border-line bg-panel p-5 text-[13px]";

/** The color of what is said of a state. */
export const TONE: Record<Look, string> = { running: "text-blue", waiting: "text-yellow", quiet: "text-yellow", ok: "text-green", error: "text-red", timeout: "text-red", pending: "text-dim", blocked: "text-dim", idle: "text-dim", off: "text-dim", deepseek: "text-dim", unconnected: "text-dim", stopped: "text-dim", lost: "text-dim", resumable: "text-accent" };

type IconName = Parameters<typeof Icon>[0]["name"];
const FACES = ["architect", "developer", "debugger", "tester", "reviewer", "researcher"] as const satisfies IconName[];
/** The icon of an agent: its own for those phx starts with. */
export const faceOf = (id: string | undefined): IconName => FACES.find((f) => f === id) ?? "agent";
