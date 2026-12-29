import type { Said } from "../lib/conversations.js";
import { withoutAsides } from "../lib/aside.js";
import type { Tab } from "./types.js";

/**
 * What was said in the tab, both sides, without asides and subagents. Undefined when nothing was
 * sent from this screen: a conversation only opened is not phx's to copy.
 */
export function conversationOf(tab: Tab): Said[] | undefined {
  const blocks = withoutAsides(tab.blocks);
  if (!blocks.some((b) => b.kind === "user" && b.at)) return undefined;
  const out: Said[] = [];
  for (const b of blocks) {
    if (b.kind === "user") out.push({ role: "user", text: b.text, ...(b.uuid ? { uuid: b.uuid } : {}) });
    if (b.kind !== "text" || b.agent || !b.text.trim()) continue;
    out.push({ role: "assistant", text: b.text.trim() });
  }
  return out.length ? out : undefined;
}
