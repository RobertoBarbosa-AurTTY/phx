"use server";

import { refresh } from "next/cache";
import { headers } from "next/headers";
import { type Change, isDate, MAX_TEXT } from "@/lib/agenda";
import { setArchived, trashConversation } from "@/lib/conversations";
import { saveChange } from "@/lib/read-schedule";
import { isSessionId } from "@/lib/reference";

/** There is no login: only this computer may change things. Next already refuses other sites (Origin). */
async function isLocal() {
  const host = (await headers()).get("host")?.replace(/:\d+$/, "");
  return host === "localhost" || host === "127.0.0.1";
}

/** Marks something on the study calendar. Returns what went wrong, or undefined. */
export async function changeAgenda(c: Change): Promise<string | undefined> {
  if (!(await isLocal())) return "Só este computador pode mudar a agenda.";
  const text = (t: unknown) => typeof t === "string" && t.trim() === t && t.length > 0 && t.length <= MAX_TEXT && !/[\r\n]/.test(t);
  const valid =
    isDate(c?.date) &&
    ((c.do === "close" && typeof c.closed === "boolean") || (c.do === "remove" && text(c.text)) || (c.do === "set" && text(c.text) && typeof c.done === "boolean" && (c.from === undefined || isDate(c.from))));
  if (!valid) return "Mudança inválida.";
  try {
    await saveChange(c);
  } catch (error) {
    console.error("agenda:", error);
    return "Não consegui salvar na agenda. Tente de novo.";
  }
  refresh();
}

/** Changes a saved conversation. Returns what went wrong, or undefined. */
export async function changeConversation(id: string, change: "archive" | "unarchive" | "delete"): Promise<string | undefined> {
  if (!(await isLocal())) return "Only this computer can change conversations.";
  if (!isSessionId(id)) return "Unknown conversation.";
  try {
    if (change === "delete") return await trashConversation(id);
    if (change !== "archive" && change !== "unarchive") return "Unknown change.";
    await setArchived(id, change === "archive");
  } catch (error) {
    console.error(`${change} conversation:`, error);
    return `Could not ${change} the conversation.`;
  }
}
