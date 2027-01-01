import { LIBRARY } from "./library";

/** Commands that have a page here; the others go to phx. */
export const COMMAND_PAGES: Record<string, string> = { learning: "/memory", library: LIBRARY };
/** Commands that do something without anything after them: Enter in the "/" menu runs them at once. */
export const RUN_AT_ONCE = new Set("new update clear learning library tickets agents flows model usage details test trace spending good bad balance notes help filter chat agent close economy effort logs restart work compact context cost deepseek sandbase tab isolation resume".split(" ").concat("deepclaude pro", "deepclaude flash"));

export const EFFORTS = ["low", "medium", "high"];

export const SHORTCUTS: [string, string][] = [
  ["Enter", "send (while phx answers: goes to the queue)"],
  ["Shift Enter", "new line"],
  ["/  @  !", "command, file, shell"],
  ["↑", "with the box empty: the last message again"],
  ["Ctrl V", "paste a picture in the message"],
  ["Esc", "twice: stop the answer; once: close what is open; in the other pages, go back to the chat"],
  ["Shift Tab", "switch between agent and chat mode (in the message box)"],
  ["Alt 1…9", "go to a tab"],
  ["Ctrl K", "commands, from anywhere"],
  ["Ctrl D", "today's usage and savings"],
  ["Ctrl H", "today's requests and the closed tickets"],
  ["Ctrl B", "show or hide the sidebar"],
  ["← →  ↑ ↓", "in a book: turn the page, read on"],
  ["F1", "this help"],
];
