/**
 * Wires the App's hooks together and returns them as one object, `Ctl`, that
 * the input routers (keyboard, mouse, slash commands, palette) receive.
 *
 * Dependency order: core → view → sessions → flows → tickets → agents →
 * file editor / logs / code editor / workspace / sync. A hook only reaches hooks
 * created before it; session events reach later ones through `listeners`.
 */
import { useApp } from "ink";
import { useRef } from "react";
import { runNvim } from "../../lib/nvim.js";
import { term } from "../../lib/terminal.js";
import type { AppState } from "../../state/types.js";
import { useAgents } from "../hooks/useAgents.js";
import { useAppCore } from "../hooks/useAppCore.js";
import { useCodeEdit } from "../hooks/useCodeEdit.js";
import { useFileEditor } from "../hooks/useFileEditor.js";
import { useFocusLock } from "../hooks/useFocusLock.js";
import { useFlows } from "../hooks/useFlows.js";
import { useLogsPanel } from "../hooks/useLogsPanel.js";
import { usePlanUsage } from "../hooks/usePlanUsage.js";
import { type SessionListeners, useSessions } from "../hooks/useSessions.js";
import { useSync } from "../hooks/useSync.js";
import { useTickets } from "../hooks/useTickets.js";
import { useViewState } from "../hooks/useViewState.js";
import { useWorkspace } from "../hooks/useWorkspace.js";

export function useController(initial: AppState) {
  const { exit, suspendTerminal } = useApp();
  const lock = useFocusLock();
  const core = useAppCore(initial);
  const view = useViewState();
  const listeners = useRef<SessionListeners>({ ticketsChanged: () => {}, ticketEvent: () => {}, turnEnd: () => {} });
  const sessions = useSessions(core, view, listeners);
  usePlanUsage(core);
  const flows = useFlows(core, view, sessions, listeners);
  const tickets = useTickets(core, view, flows, listeners);
  const agents = useAgents(core, view, sessions);
  const files = useFileEditor(core, view, { sessions, agents, tickets, flows });
  const logs = useLogsPanel(core, view, sessions, flows);
  const code = useCodeEdit(core, view, sessions);
  const workspace = useWorkspace(core, view, sessions);
  const sync = useSync(core, view, { sessions, agents, flows, tickets });

  const quit = () => {
    logs.stopLogs();
    sessions.stopAll();
    exit();
  };

  /** Hands the terminal to Neovim and takes it back when it quits. */
  const editInNvim = async (file: string) => {
    const tab = core.tab;
    const answer = tab.blocks.findLast((b) => b.kind === "text")?.text;
    try {
      await suspendTerminal(async () => {
        // phx's own reader of the real stdin would otherwise eat part of what is typed.
        process.stdin.pause();
        process.stdout.write(term.mouseOff + term.resetBackground);
        try {
          await runNvim(tab.cwd, file, answer);
        } finally {
          process.stdin.resume();
        }
      });
    } catch (e) {
      core.notice(`nvim: ${(e as Error).message}`, "error");
    } finally {
      process.stdout.write(term.mouseOn + term.background(core.theme.bg));
    }
  };

  return { lock, editInNvim, core, view, sessions, flows, tickets, agents, files, logs, code, workspace, sync, quit };
}

export type Ctl = ReturnType<typeof useController>;
