"use client";

import { useEffect, useRef, useState } from "react";
import type { Agent } from "@/lib/agents";
import { EscClose } from "./esc-close";
import { Icon } from "./icons";

const effortColor = (e?: string) => (!e ? "text-dim" : e === "low" ? "text-green" : e === "medium" ? "text-yellow" : "text-accent");

interface Props {
  agents?: Agent[];
  error?: string;
  /** Id of the one in use. */
  active: string;
  onUse: (agent: Agent) => void;
  onRetry: () => void;
  /** Its place in the list; the first one has no file. */
  onEdit: (index: number) => void;
  onNew: () => void;
}

/** phx's /agents: the list, and what the marked one does. Arrows mark, Enter or a double click uses it. */
export function AgentsPanel({ agents, error, active, onUse, onRetry, onEdit, onNew }: Props) {
  const [marked, setMarked] = useState(active);
  const list = useRef<HTMLDivElement>(null);
  const at = Math.max(0, agents?.findIndex((a) => a.id === marked) ?? 0);
  const agent = agents?.[at];

  // The arrows work as soon as the list is there.
  const ready = !!agents;
  useEffect(() => {
    if (ready) list.current?.focus();
  }, [ready]);

  const mark = (i: number) => {
    setMarked(agents![i]!.id);
    list.current?.querySelectorAll<HTMLElement>("[role=option]")[i]?.scrollIntoView({ block: "nearest" });
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (!agents) return;
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: agents.length - 1 }[e.key];
    if (to !== undefined) mark(Math.min(agents.length - 1, Math.max(0, to)));
    else if (e.key === "Enter" && agent) onUse(agent);
    else return;
    e.preventDefault();
  };

  return (
    <div className="p-6">
      <div className="flex items-baseline justify-between gap-4">
        <h2 id="agents-title" className="text-lg font-bold text-accent">
          agents
        </h2>
        <EscClose />
      </div>

      {!agents && !error && (
        <p role="status" className="py-24 text-center text-dim">
          reading the agents…
        </p>
      )}
      {!agents && error && (
        <div role="alert" className="py-20 text-center">
          <p className="text-red">{error}</p>
          <button onClick={onRetry} className="mt-4 rounded bg-selected px-3 py-1.5 font-bold hover:bg-line">
            Try again
          </button>
        </div>
      )}

      {agents && agent && (
        <div className="mt-4 grid gap-5 sm:h-[min(25rem,62dvh)] sm:grid-cols-[minmax(0,1fr)_minmax(0,1.35fr)] sm:grid-rows-[minmax(0,1fr)]">
          <div ref={list} role="listbox" tabIndex={0} aria-label="Agents" aria-activedescendant={`agent-${agent.id}`} onKeyDown={onKeyDown} className="max-h-[38dvh] space-y-1 sm:max-h-none overflow-y-auto rounded-box outline-none">
            {agents.map((a, i) => (
              <div
                key={a.id}
                id={`agent-${a.id}`}
                role="option"
                aria-selected={i === at}
                onClick={() => mark(i)}
                onDoubleClick={() => onUse(a)}
                className="group flex cursor-pointer items-center gap-2.5 rounded border border-transparent px-2.5 py-2 hover:bg-raised aria-selected:border-line aria-selected:bg-selected"
              >
                <Icon name="agent" glow="accent" />
                <span className="min-w-0 flex-1 truncate font-bold text-white">{a.name}</span>
                {a.id === active ? <span className="text-xs text-green">● in use</span> : <span className={`text-xs ${effortColor(a.effort)}`}>{a.effort}</span>}
              </div>
            ))}
          </div>

          {/* The same height for every agent: the panel does not jump from one to the other. */}
          <section aria-label={agent.name} className="flex min-w-0 flex-col overflow-y-auto rounded-box border border-line bg-raised p-4 max-sm:h-[21rem]">
            <h3 className="font-bold text-white">{agent.name}</h3>
            <p className="mt-1 break-words">{agent.description}</p>
            <dl className="mt-3 flex flex-wrap gap-x-5 gap-y-1 text-xs text-dim">
              <Fact name="effort" value={agent.effort ?? "current"} color={effortColor(agent.effort)} />
              <Fact name="model" value={agent.model ?? "current"} color={agent.model ? "text-white" : "text-dim"} />
              <Fact name="scope" value={!agent.id ? "built-in" : agent.project ? "this project" : "every project"} color="text-text" />
            </dl>
            {agent.path && <p className="mt-1 text-xs break-all text-dim">{agent.path}</p>}
            {agent.prompt && (
              <div key={agent.id} tabIndex={0} aria-label="Its instructions" role="region" className="mt-3 min-h-16 flex-1 overflow-y-auto border-l-2 border-line pl-3 mb-4 text-xs break-words whitespace-pre-wrap text-dim">
                {agent.prompt}
              </div>
            )}
            <div className="mt-auto flex shrink-0 flex-wrap gap-2">
              <button onClick={() => onUse(agent)} disabled={agent.id === active} className="rounded bg-accent px-4 py-1.5 font-bold text-bg disabled:cursor-default disabled:bg-selected disabled:text-dim">
                {agent.id === active ? "In use" : `Use ${agent.name}`}
              </button>
              {agent.id && (
                <button onClick={() => onEdit(at)} className="rounded bg-selected px-4 py-1.5 hover:bg-line">
                  Edit
                </button>
              )}
              <button onClick={onNew} className="ml-auto rounded bg-selected px-4 py-1.5 hover:bg-line">
                New
              </button>
            </div>
          </section>
        </div>
      )}
      <p className="mt-4 text-xs text-dim max-sm:hidden">
        <kbd className="font-bold text-text">↑↓</kbd> choose · <kbd className="font-bold text-text">enter</kbd> use
      </p>
    </div>
  );
}

function Fact({ name, value, color }: { name: string; value: string; color: string }) {
  return (
    <div className="flex gap-1.5">
      <dt>{name}</dt>
      <dd className={color}>{value}</dd>
    </div>
  );
}
