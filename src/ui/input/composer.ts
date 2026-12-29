/**
 * The message input: submitting (`!shell`, `/command` or a message, queued
 * while the tab is busy), ctrl+v paste (image → attachment, text → input) and
 * accepting a completion.
 */
import { clipboardImage, clipboardText } from "../../lib/image.js";
import { runShell } from "../../lib/system.js";
import type { Ctl } from "../app/controller.js";
import { normalizeNewlines } from "../app/keys.js";
import type { Screen } from "../app/screen.js";
import * as ed from "../editor.js";
import { runCommand } from "./slashCommands.js";

export function submit(ctl: Ctl, current: ed.Editor = ctl.view.editor) {
  const { core, view, sessions } = ctl;
  const { tab, dispatch } = core;
  const display = current.value;
  // Markers of long pastes go out as the full text; the bubble keeps the marker.
  const text = [...view.pastes.current].reduce((s, [tag, full]) => s.replaceAll(tag, full), display);
  const images = view.attachments[tab.id] ?? [];
  // Enter on an empty input lets a stopped queue go out.
  if (!text.trim() && images.length === 0) return tab.held ? sessions.resume(tab.id) : undefined;
  // An id left over from another conversation in this tab is not an edit.
  const editing = tab.blocks.find((b) => b.id === view.editing[tab.id])?.id;
  if (editing && tab.busy) return core.notice("stop the answer (or wait) before sending an edited message", "error", tab.id);
  view.history.current = [display, ...view.history.current.filter((h) => h !== display)].slice(0, 100);
  view.historyPos.current = -1;
  view.setEditor(ed.emptyEditor);
  view.setDismissed(undefined);

  // `!cmd` runs in the tab's directory and shows the output in the chat.
  if (display.startsWith("!")) {
    const command = text.slice(1).trim();
    if (!command) return;
    const tabId = tab.id;
    runShell(command, tab.cwd).then(({ output, exitCode }) => dispatch({ type: "shell", tabId, command, output, exitCode }));
    view.setScroll(0);
    return;
  }
  if (display.startsWith("/")) {
    const [, name = "", arg = ""] = text.match(/^\/(\S+)\s*([\s\S]*)$/) ?? [];
    if (runCommand(ctl, name, arg.trim())) return;
  }
  const shown = display === text ? undefined : display;
  const reply = view.replyTo[tab.id];
  const aside = !!view.asideOn[tab.id];
  view.setAttachments((a) => ({ ...a, [tab.id]: [] }));
  if (reply) view.clearReply(tab.id);
  if (editing) view.clearEditing(tab.id);
  // A stopped queue goes out first: what you write now joins the end of it.
  if (tab.busy || (tab.held && !editing)) {
    if (!tab.busy) sessions.resume(tab.id);
    dispatch({ type: "queue", tabId: tab.id, item: { text, images, reply, aside, display: shown } });
    return;
  }
  sessions.send(tab, text, images, reply, aside, shown, editing);
}

/** Pastes into the input; a long text becomes a `[pasted #n · N lines]` marker, like Claude Code. */
export function pasteText(ctl: Ctl, text: string) {
  const { view } = ctl;
  const lines = text.split("\n").length;
  if (lines <= 10 && text.length <= 1000) return view.setEditor((e) => ed.insert(e, text));
  const tag = `[pasted #${view.pastes.current.size + 1} · ${lines} lines]`;
  view.pastes.current.set(tag, text);
  view.setEditor((e) => ed.insert(e, tag));
}

/** ctrl+v: an image in the clipboard becomes an attachment; text is pasted as usual. */
export async function pasteFromClipboard(ctl: Ctl) {
  const { view, core } = ctl;
  const tabId = ctl.core.tab.id;
  const image = await clipboardImage();
  if (image) {
    view.setAttachments((a) => ({ ...a, [tabId]: [...(a[tabId] ?? []), image] }));
    view.setFocus("input");
    return;
  }
  const text = normalizeNewlines(await clipboardText());
  if (text) pasteText(ctl, text);
  else core.notice("clipboard empty or unavailable · install wl-clipboard (Wayland) or xclip (X11)", "error");
}

/** Replaces the token under the cursor with the highlighted suggestion; false if nothing changed. */
export function acceptSuggestion(ctl: Ctl, screen: Screen): boolean {
  const { view } = ctl;
  const item = screen.suggestions[screen.suggestSel];
  const token = screen.token;
  if (!item || !token) return false;
  const current = view.editor.value.slice(token.start, view.editor.cursor);
  if (current === item.label) return false;
  view.setEditor(ed.replaceToken(view.editor, token.start, item.label + " "));
  view.setSuggestIndex(0);
  return true;
}
