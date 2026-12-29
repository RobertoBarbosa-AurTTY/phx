/** The ACP backends (agents that speak the Agent Client Protocol instead of `claude -p`): only Grok today. */
import type { Agent } from "../state/types.js";
import { AcpSession, type AcpOptions, type AcpProvider } from "./acp.js";
import { grokProvider, isGrokModel } from "./grok.js";

export const ACP_PROVIDERS: AcpProvider[] = [grokProvider];

/** The ACP agent a model name selects (`grok…`); undefined means Claude Code. */
export function acpProviderFor(model: string | undefined): AcpProvider | undefined {
  return isGrokModel(model) ? grokProvider : undefined;
}

/** Which ACP agent a tab's session id belongs to; undefined for a Claude session. */
export function sessionAgent(sessionId: string | undefined): Agent | undefined {
  return sessionId ? ACP_PROVIDERS.find((p) => sessionId.startsWith(p.prefix))?.agent : undefined;
}

export function newAcpSession(provider: AcpProvider, options: AcpOptions): AcpSession {
  return new AcpSession(provider, options);
}

/** Folders where a tab's relative image paths may point: its cwd, then the agent's session folder. */
export function imageRoots(cwd: string, sessionId: string | undefined): string[] {
  const provider = sessionId ? ACP_PROVIDERS.find((p) => sessionId.startsWith(p.prefix)) : undefined;
  const dir = provider?.sessionDir?.(cwd, sessionId!.slice(provider.prefix.length));
  return dir ? [cwd, dir] : [cwd];
}
