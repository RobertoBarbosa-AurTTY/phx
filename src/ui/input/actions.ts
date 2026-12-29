/**
 * Click actions. Rows put an `action` id on segments ("kind:rest"); a click
 * (or ⏎ on a selected chat row) runs it here.
 *
 *   tab:<i> tabclose:<i> newtab          header tabs
 *   conv:0  conv:<session id>            sidebar "new conversation", a saved conversation
 *   convdel:<id> convdel-yes:<id> convdel-no   trash a saved conversation (asks first)
 *   tool:<id> group:<id> msg:<id>        chat rows (msg selects a message; ⏎ again or r replies)
 *   seeteam:<agent id>                   from the bar above the input to that agent in the chat
 *   reply:<id> unreply                   quote a message, or clear the quote
 *   edit:<id> unedit                     edit a sent prompt (the next send replaces it), or give up
 *   queue-edit:<i> queue-rm:<i>          take a queued message back to the input, or drop it
 *   queue-resume                         send a stopped queue
 *   aside:toggle                         inside / outside the session context
 *   undo:<id>
 *   perm:y|Y|n|e                         permission buttons
 *   cedit:<what> ce:save|cancel          code editors
 *   logs:… src:<line>:<path>             logs panel, stack-trace links
 *   book:<page>:<slug> reader…           library citations and the book reader
 *   learn…                               panels, selections and button of /learning
 *   agent… ticket… flow…                 overlays and flow cards
 *   histtab:requests|tickets             tabs of the ctrl+h history panel
 *   img:<path>                           open an image from an answer
 *   copy:<id> usage palette theme quit…  misc buttons
 */
import { tabModel } from "../../state/reducer.js";
import { deepseekBalance, deepseekPeak, deepseekPeakHoursLocal, deepseekRate, isDeepseekModel } from "../../providers/deepseek.js";
import { grokUsage, isGrokModel } from "../../providers/grok.js";
import { imageRoots } from "../../providers/index.js";
import { writeFileSync } from "node:fs";
import { usd } from "../../lib/format.js";
import { openModels, pickModel } from "./models.js";
import { openImage, resolveImage } from "../../lib/imagePreview.js";
import type { TicketStatus } from "../../lib/tickets.js";
import { copyToClipboard } from "../../lib/clipboard.js";
import { replyFromBlock } from "../../lib/reply.js";
import { libraryBooks } from "../../lib/knowledge.js";
import { learningClick } from "./learning.js";
import { mentionPage, openReader, turnPage } from "./reader.js";
import { copyStore } from "../../text/markdown.js";
import { EFFORTS } from "../app/commands.js";
import { fetchUsageReport } from "../../lib/usageReport.js";
import { applyUsageReport, limitsFromUsageReport } from "../../claude/streamJson.js";
import type { Ctl } from "../app/controller.js";
import type { Screen } from "../app/screen.js";
import * as ed from "../editor.js";
import { ticketsShown } from "../overlays/index.js";
import { submit } from "./composer.js";

/** Switches the tab of the ctrl+h history panel. */
function historyTab(view: Ctl["view"], tab: string): void {
  const o = view.overlay;
  if (o?.kind === "history") view.setOverlay({ ...o, tab: tab === "tickets" ? "tickets" : "requests" });
}

/** Trashes a saved conversation and refreshes the sidebar history. */
export function deleteSaved(ctl: Ctl, sessionId: string): void {
  const title = ctl.tickets.conversations.find((c) => c.id === sessionId)?.title ?? "conversation";
  ctl.workspace.deleteConversation(sessionId, title, () => ctl.tickets.reloadTickets());
}

/** Pins a chat message as the quote above the input and moves the cursor there. */
function quoteMessage(ctl: Ctl, blockId: string): void {
  const { core, view } = ctl;
  const block = core.tab.blocks.find((b) => b.id === blockId);
  const reply = block && replyFromBlock(block);
  if (!reply) return core.notice("that message has no text to reply to");
  view.setReplyTo((r) => ({ ...r, [core.tab.id]: reply }));
  view.setSelectedTool(`msg:${blockId}`);
  view.setFocus("input");
}

/** Puts a sent prompt in the input; the next send takes its place (composer.ts). */
function editMessage(ctl: Ctl, blockId: string): void {
  const { core, view } = ctl;
  const { tab } = core;
  const block = tab.blocks.find((b) => b.id === blockId);
  if (block?.kind !== "user" || !block.uuid) return core.notice("this message cannot be edited: copy it and send it again", "error");
  if (tab.busy) return core.notice("stop the answer (or wait) before editing a message", "error");
  view.setEditing((e) => ({ ...e, [tab.id]: blockId }));
  // The quote it was sent with goes again with the new version.
  view.setReplyTo((r) => ({ ...r, [tab.id]: block.reply }));
  view.setEditor(ed.setText(block.text));
  view.setFocus("input");
}

/** Takes a queued message out of the queue and back into the input, with what it carried. */
function editQueued(ctl: Ctl, index: number): void {
  const { core, view, sessions } = ctl;
  const { tab } = core;
  const q = tab.queue[index];
  if (!q) return;
  sessions.unqueue(tab.id, index);
  // The shorter `display` only stands for the text if its paste markers still expand to it.
  const expanded = q.display && [...view.pastes.current].reduce((s, [tag, full]) => s.replaceAll(tag, full), q.display);
  view.setEditor(ed.setText(q.display && expanded === q.text ? q.display : q.text));
  view.setAttachments((a) => ({ ...a, [tab.id]: q.images ?? [] }));
  view.setReplyTo((r) => ({ ...r, [tab.id]: q.reply }));
  if (!!q.aside !== !!view.asideOn[tab.id]) view.toggleAside(tab.id);
  // It was never sent: sending it again must not replace an older prompt.
  view.clearEditing(tab.id);
  view.setFocus("input");
}

/** Gives up an edit: the input empties, so the old text is not sent again by accident. */
export function cancelEdit(ctl: Ctl): void {
  const { core, view } = ctl;
  view.clearEditing(core.tab.id);
  view.clearReply(core.tab.id);
  view.setEditor(ed.emptyEditor);
}

export function runAction(ctl: Ctl, screen: Screen, action: string): void {
  const { core, view, workspace: ws, sessions, agents, tickets, flows, files, logs, code } = ctl;
  const { state, tab, dispatch, notice } = core;
  const { overlay, setOverlay } = view;
  const [kind, ...restParts] = action.split(":");
  const rest = restParts.join(":");
  switch (kind) {
    // ---- header and chrome
    case "tab":
      return ws.switchTab(Number(rest));
    case "tabclose": {
      const target = state.tabs[Number(rest)];
      return target ? ws.closeTab(target) : undefined;
    }
    case "newtab":
      return ws.openNewTabPrompt();
    case "help":
      return setOverlay({ kind: "help" });
    case "mode":
      return ws.toggleMode();
    case "effort":
      // economical → medium → high → economical, the same as /effort.
      return ws.setEffort(EFFORTS[(EFFORTS.indexOf(state.effort) + 1) % EFFORTS.length]);
    case "palette":
      if (rest && overlay?.kind === "palette") {
        const item = screen.paletteFiltered[Number(rest)];
        setOverlay(null);
        item?.run();
        return;
      }
      return setOverlay({ kind: "palette", query: "", index: 0 });
    case "sidebar":
      return dispatch({ type: "toggle-sidebar" });
    case "sync":
      return ctl.sync.syncNow();
    case "theme":
      return ws.cycleTheme();
    case "quit":
      return ctl.quit();
    case "focus":
      if (overlay) return;
      return view.setFocus("input");
    case "bottom":
      return view.setScroll(0);

    // ---- sidebar
    case "sidebar-expand":
      return dispatch({ type: "set-sidebar-mini", mini: false });
    case "conv":
      view.setConfirmDelete(undefined);
      return rest === "0" ? ws.newConversation() : ws.openConversation(rest);
    case "convdel":
      view.setFocus("sidebar");
      return view.setConfirmDelete(rest);
    case "convdel-yes":
      return deleteSaved(ctl, rest);
    case "convdel-no":
      return view.setConfirmDelete(undefined);

    // ---- chat
    case "tool":
      view.setFocus("chat");
      view.setSelectedTool(action);
      return dispatch({ type: "toggle-tool", tabId: tab.id, toolId: rest });
    case "group":
      view.setFocus("chat");
      view.setSelectedTool(action);
      return view.toggleGroup(action);
    case "seeteam":
      view.setFocus("chat");
      view.setSelectedTool(`group:agent:${rest}`);
      return screen.ensureVisible(`group:agent:${rest}`);
    case "msg":
      // First click (or ⏎) selects the message; the next one quotes it.
      view.setFocus("chat");
      if (view.selectedTool === action) return quoteMessage(ctl, rest);
      view.setSelectedTool(action);
      return screen.ensureVisible(action);
    case "reply":
      return quoteMessage(ctl, rest);
    case "unreply":
      return view.clearReply(tab.id);
    case "edit":
      return editMessage(ctl, rest);
    case "unedit":
      return cancelEdit(ctl);
    case "queue-edit":
      return editQueued(ctl, Number(rest));
    case "queue-rm":
      return sessions.unqueue(tab.id, Number(rest));
    case "queue-resume":
      return sessions.resume(tab.id);
    case "aside":
      if (rest === "toggle") view.toggleAside(tab.id);
      return;
    case "perm":
      if (!tab.permission) return;
      if (rest === "y") return sessions.answerPermission("allow");
      if (rest === "Y") return sessions.answerPermission("always");
      if (rest === "n") return sessions.answerPermission("deny");
      if (rest === "e") return code.startCodeEdit("perm");
      return;
    case "undo":
      return ws.undoTurn(rest);
    case "img": {
      // An image in an answer: open the file full size in a desktop viewer.
      const path = resolveImage(rest, imageRoots(tab.cwd, tab.sessionId));
      if (!path) return notice(`image not found: ${rest}`, "error");
      if (!openImage(path)) return notice(`no image viewer installed · file: ${path}`, "error");
      return;
    }
    case "copy": {
      const text = copyStore.get(action);
      if (text === undefined) return;
      copyToClipboard(text).then(() => {
        view.setCopied(action);
        setTimeout(() => view.setCopied((c) => (c === action ? undefined : c)), 1500);
      });
      return;
    }

    // ---- input
    case "suggest": {
      const item = screen.suggestions[Number(rest)];
      const token = screen.token;
      if (item && token?.kind === "/") return submit(ctl, ed.setText(item.label));
      if (item && token) {
        view.setEditor(ed.replaceToken(view.editor, token.start, item.label + " "));
        view.setSuggestIndex(0);
        view.setFocus("input");
      }
      return;
    }
    case "rmimg":
      return view.setAttachments((a) => ({ ...a, [tab.id]: (a[tab.id] ?? []).filter((_, i) => i !== Number(rest)) }));

    // ---- code editors
    case "cedit":
      return code.startCodeEdit(rest);
    case "ce":
      // Cancel in the .md editor goes to the agent list, whatever list it came from.
      if (overlay?.kind === "agent-edit") return rest === "save" ? files.saveFile(overlay) : agents.openAgents();
      if (overlay?.kind === "note-edit" && rest === "save") {
        try {
          writeFileSync(overlay.path, overlay.ce.editor.value);
        } catch (err) {
          return setOverlay({ ...overlay, error: `couldn't save: ${(err as Error).message}` });
        }
        return setOverlay({ ...overlay, ce: { ...overlay.ce, original: overlay.ce.editor.value }, error: undefined });
      }
      return rest === "save" ? code.saveCodeEdit() : code.cancelCodeEdit();

    // ---- logs and source links
    case "logs": {
      if (rest === "errors") return logs.toggleErrorsOnly();
      if (rest === "investigate") return logs.investigate();
      if (rest === "fix") return logs.fixTests();
      if (rest === "clear") return logs.streamRef.current?.clear();
      if (rest === "close") return logs.closeLogs();
      if (rest === "copy") return void logs.copyDetail();
      if (rest === "back") return logs.setLogsView((v) => ({ ...v, detail: undefined }));
      if (rest.startsWith("sel:")) {
        // A click opens the line's detail (full text, stack trace, JSON expanded).
        view.setFocus("logs");
        const i = Number(rest.slice(4));
        return logs.setLogsView((v) => ({ ...v, selected: i, detail: i, detailScroll: 0 }));
      }
      return;
    }
    case "src": {
      const line = Number(rest.slice(0, rest.indexOf(":")));
      return setOverlay({ kind: "source", path: rest.slice(rest.indexOf(":") + 1), line });
    }
    case "srcmention":
      return overlay?.kind === "source" ? ws.mentionSource(overlay.path, overlay.line) : undefined;

    // ---- book reader (library citations in the chat, and its buttons)
    case "book": {
      const page = Number(rest.slice(0, rest.indexOf(":")));
      return openReader(ctl, rest.slice(rest.indexOf(":") + 1), page);
    }
    case "readerbook": {
      if (overlay?.kind !== "reader") return;
      const i = Number(rest);
      const book = libraryBooks()[i];
      // First click selects, a click on the selected row opens it.
      if (i !== overlay.index || !book) return setOverlay({ ...overlay, index: i });
      return setOverlay({ kind: "reader", slug: book.slug, page: 1, scroll: 0, index: i });
    }
    case "readerprev":
    case "readernext":
      // rest: how many pages a turn moves (2 in a two-page spread).
      return overlay?.kind === "reader" ? turnPage(ctl, overlay, (kind === "readerprev" ? -1 : 1) * (Number(rest) || 1)) : undefined;
    case "readermention":
      return overlay?.kind === "reader" ? mentionPage(ctl, overlay, Number(rest) || 1) : undefined;

    // ---- learning panel
    case "learnpanel":
    case "learnweek":
    case "learncell":
    case "learnbook":
    case "learndot":
    case "learnbench":
      return overlay?.kind === "learning" ? learningClick(ctl, overlay, kind, rest) : undefined;

    // ---- model picker
    case "models":
      return openModels(ctl);
    case "modelpick": {
      if (overlay?.kind !== "models") return;
      const i = Number(rest);
      // First click selects, a click on the selected row uses it.
      if (i !== overlay.index) return setOverlay({ ...overlay, index: i });
      return pickModel(ctl, i);
    }

    // ---- agents
    case "agents":
      return agents.openAgents();
    case "agentpick": {
      if (overlay?.kind !== "agents") return;
      const i = Number(rest);
      // First click selects, a click on the selected row uses it.
      if (i !== overlay.index) return setOverlay({ ...overlay, index: i });
      setOverlay(null);
      return agents.setAgent(i ? agents.agents[i - 1]?.id : undefined);
    }
    case "agentedit": {
      const a = agents.agents[Number(rest) - 1];
      return a ? files.editFile(a.path) : undefined;
    }
    case "agentnew":
      return setOverlay({ kind: "prompt", purpose: "new-agent", title: "New agent name (e.g. Reviewer)", editor: ed.emptyEditor });

    // ---- flows
    case "flow": {
      const [verb, id] = [rest.slice(0, rest.indexOf(":")), rest.slice(rest.indexOf(":") + 1)];
      if (verb === "skip") return flows.skipFlow(tab.id, id);
      return void flows.runFlow(tab.id, id);
    }
    case "flowpick": {
      if (overlay?.kind !== "flows") return;
      const i = Number(rest);
      if (i !== overlay.index) return setOverlay({ ...overlay, index: i });
      const f = flows.flows[i];
      if (!f) return;
      if (f.trigger === "always" || !f.steps.length) return files.editFile(f.path, "flows");
      setOverlay(null);
      return flows.runFlowNow(f);
    }
    case "flowrun": {
      const f = flows.flows[Number(rest)];
      setOverlay(null);
      return f ? flows.runFlowNow(f) : undefined;
    }
    case "flowedit": {
      const f = flows.flows[Number(rest)];
      return f ? files.editFile(f.path, "flows") : undefined;
    }
    case "flownew":
      return setOverlay({ kind: "prompt", purpose: "new-flow", title: "Flow name (e.g. Delivery)", editor: ed.emptyEditor });

    // ---- tickets
    case "tickets":
      return tickets.openTickets(rest === "all");
    case "histtab":
      return historyTab(view, rest);
    case "ticketopen": {
      const x = tickets.allTickets.find((y) => y.id === Number(rest));
      if (!x) return;
      const all = x.status !== "open";
      return setOverlay({ kind: "tickets", index: Math.max(0, ticketsShown(tickets, all).indexOf(x)), all });
    }
    case "ticketfilter":
      return overlay?.kind === "tickets" ? setOverlay({ ...overlay, all: rest === "1", index: 0 }) : undefined;
    case "ticketpick":
      return overlay?.kind === "tickets" ? setOverlay({ ...overlay, index: Number(rest) }) : undefined;
    case "ticketset":
    case "ticketedit": {
      if (overlay?.kind !== "tickets") return;
      const x = ticketsShown(tickets, overlay.all)[overlay.index];
      if (!x) return;
      return kind === "ticketedit" ? files.editFile(x.path, "tickets") : tickets.askTicketResult(x, rest as TicketStatus);
    }

    // ---- plan usage (status bar)
    case "usage": {
      const model = tabModel(tab, state, agents.activeAgent?.model);
      if (isDeepseekModel(model)) return deepseekReport(ctl, model!);
      if (isGrokModel(model)) {
        void grokUsage().then((limits) => {
          if (!limits) return ctl.core.notice("Grok did not report its plan usage now", "error");
          ctl.core.dispatch({ type: "set-limits", limits });
          ctl.core.notice(`Grok: ${Math.round(limits.week! * 100)}% of the weekly quota used${limits.weekResets ? `, resets ${new Date(limits.weekResets * 1000).toLocaleString("en-GB", { dateStyle: "short", timeStyle: "short" })}` : ""}`);
        });
        return;
      }
      return openUsage(ctl);
    }
  }
}

/** DeepSeek bills per token: balance (asked fresh), this conversation's estimate, current prices and peak hours. */
/**
 * Claude Code's /usage in a popup: fetched in its own `claude -p` call, so the report never enters
 * the conversation. Its percentages also refresh the plan gauge in the status bar.
 */
export function openUsage(ctl: Ctl): void {
  const { setOverlay } = ctl.view;
  const { dispatch, stateRef } = ctl.core;
  setOverlay({ kind: "usage" });
  // Only fills the popup if it is still the one waiting (the user may have closed it).
  const fill = (o: { text?: string; error?: string }) => setOverlay((cur) => (cur?.kind === "usage" && !cur.text && !cur.error ? { kind: "usage", ...o } : cur));
  fetchUsageReport().then(
    (text) => {
      fill({ text });
      const r = limitsFromUsageReport(text);
      if (r) dispatch({ type: "set-limits", limits: applyUsageReport(stateRef.current.limits, r) });
    },
    (e: Error) => fill({ error: e.message }),
  );
}

export function deepseekReport(ctl: Ctl, model: string): void {
  const { tab, dispatch, notice } = ctl.core;
  const { peak, until } = deepseekPeak();
  const r = deepseekRate(model);
  const when = until.toLocaleString("en-US", { weekday: "short", hour: "2-digit", minute: "2-digit" });
  void deepseekBalance().then((balance) => {
    if (balance !== undefined) dispatch({ type: "set-deepseek-balance", usd: balance });
    // One notice per line: notices are drawn as a single wrapped line.
    for (const line of [
      `DeepSeek · balance ${balance === undefined ? "unavailable" : `$${balance.toFixed(2)}`} · this conversation ≈ ${usd(tab.costUsd ?? 0)}`,
      `${peak ? "peak (full price)" : "off-peak (half price)"} until ${when} · now: input $${r.miss.toFixed(3)}/M (cache $${r.hit.toFixed(4)}/M) · output $${r.out.toFixed(2)}/M`,
      `peak: Mon–Fri ${deepseekPeakHoursLocal()} (weekends are always off-peak)`,
    ])
      notice(line);
  });
}
