import { type ReactNode, useState } from "react";
import { draftOf, type Member, NEW_ROLE, type Role, type RoleDraft } from "@/lib/agentops";
import { messageOf, saveRole } from "@/lib/api";
import type { AppInfo } from "@/lib/engine";
import { SIDE, State, WHY } from "./parts";

const FIELD = "w-full rounded-lg border border-line bg-bg px-3 py-1.5 outline-none focus:border-accent";
const MAY = [
  ["read", "reads and searches files"],
  ["edit", "changes files"],
  ["test", "runs commands"],
] as const;
/** The form of a new agent, among the ids. */
const NEW = "";

/** What was typed and not saved, by agent: it stays while the tab is open. */
export type Drafts = Record<string, RoleDraft>;

const Field = ({ name, children }: { name: string; children: ReactNode }) => (
  <label className="mt-4 block">
    <span className="mb-1 block font-bold text-white">{name}</span>
    {children}
  </label>
);

interface Props {
  team: Role[];
  members: Member[];
  models: AppInfo["models"];
  drafts: Drafts;
  onDrafts: (change: (all: Drafts) => Drafts) => void;
}
/** The team: who is in it, on which model, what each may do and what it is told. */
export function Agents({ team, members, models, drafts, onDrafts }: Props) {
  const [open, setOpen] = useState<string>();
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const role = team.find((r) => r.id === open);
  const draft = open === undefined ? undefined : (drafts[open] ?? (role ? draftOf(role) : open === NEW ? NEW_ROLE : undefined));
  const others = members.filter((m) => !m.role).map((m) => m.id);

  async function save(what: RoleDraft): Promise<boolean> {
    setSaving(true);
    try {
      await saveRole(what);
      setError("");
      return true;
    } catch (e) {
      setError(messageOf(e));
      return false;
    } finally {
      setSaving(false);
    }
  }
  const forget = (id: string) => onDrafts(({ [id]: _, ...rest }) => rest);
  const show = (id: string | undefined) => (setOpen(id), setError(""));

  return (
    <>
      <div className="min-w-0 flex-1 overflow-y-auto p-5 text-[13px]">
        <div className="mb-3 flex items-center gap-3">
          <p className="text-dim">
            {team.length} agent{team.length === 1 ? "" : "s"} · each one is a Markdown file · a change applies from the next message
          </p>
          <button onClick={() => show(NEW)} className="ml-auto rounded-lg border border-line px-3 py-1 text-xs whitespace-nowrap hover:bg-selected">
            New agent
          </button>
        </div>
        {error && open === undefined && <p role="alert" className="mb-3 text-red">{error}</p>}
        <table className="w-full table-fixed text-left [&_td]:truncate [&_td]:px-2.5 [&_td]:py-2">
          <thead className="text-xs text-dim">
            <tr className="border-b border-line [&>th]:px-2.5 [&>th]:pb-1.5 [&>th]:font-normal">
              <th className="w-14">on</th>
              <th className="w-[24%]">agent</th>
              <th className="w-[20%]">model</th>
              <th className="w-[20%]">may</th>
              <th>state</th>
              <th className="w-24 text-right">time limit</th>
            </tr>
          </thead>
          <tbody>
            {team.map((r) => (
              <tr key={r.id} onClick={() => show(r.id)} aria-selected={r.id === open} title={r.description} className="cursor-pointer border-b border-line/50 hover:bg-panel aria-selected:bg-selected">
                <td onClick={(e) => e.stopPropagation()}>
                  <input type="checkbox" checked={r.standing !== "off"} disabled={saving} onChange={() => void save({ ...draftOf(r), enabled: r.standing === "off" })} aria-label={`${r.name} is on`} className="cursor-pointer accent-accent" />
                </td>
                <td>
                  <button className="max-w-full truncate font-bold text-white hover:text-accent">{r.name}</button>
                  {drafts[r.id] && <small className="ml-2 text-yellow">not saved</small>}
                </td>
                <td>{r.model}</td>
                <td>{r.can.join(", ")}</td>
                <td>
                  <State look={r.standing === "ready" ? "ok" : r.standing}>{r.standing === "ready" ? "ready" : undefined}</State>
                </td>
                <td className="text-right tabular-nums">{r.minutes} min</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="mt-4 text-dim">The orchestrator is the conversation itself: its model is the one chosen in the chat.</p>
        {others.length > 0 && <p className="mt-2 text-dim">Registered by themselves, and changed where they come from: {others.join(", ")}.</p>}
      </div>
      {draft && open !== undefined && (
        <Form
          key={open}
          draft={draft}
          role={role}
          models={models}
          error={error}
          saving={saving}
          changed={!!drafts[open]}
          onChange={(next) => onDrafts((all) => ({ ...all, [open]: next }))}
          onUndo={() => (forget(open), open === NEW && show(undefined))}
          // On or off is of the list, and may have changed since the first letter typed here.
          onSave={() => void save({ ...draft, enabled: role ? role.standing !== "off" : true }).then((ok) => ok && (forget(open), open === NEW && show(undefined)))}
        />
      )}
    </>
  );
}

interface FormProps {
  draft: RoleDraft;
  role?: Role;
  models: AppInfo["models"];
  error: string;
  saving: boolean;
  changed: boolean;
  onChange: (next: RoleDraft) => void;
  onUndo: () => void;
  onSave: () => void;
}
function Form({ draft, role, models, error, saving, changed, onChange, onUndo, onSave }: FormProps) {
  const set = (part: Partial<RoleDraft>) => onChange({ ...draft, ...part });
  const known = models.filter((m) => (m.group === "Claude" && !m.id.startsWith("orchestrator")) || m.group === "DeepSeek");
  return (
    <form aria-label={role?.name ?? "New agent"} onSubmit={(e) => (e.preventDefault(), onSave())} className={SIDE}>
      <div className="flex items-center gap-2">
        <h2 className="mr-auto truncate text-[15px] font-bold text-white">{role?.name ?? "New agent"}</h2>
        {(changed || !role) && (
          <button type="button" onClick={onUndo} className="rounded-lg px-2 py-1 text-xs text-dim hover:text-white">
            {role ? "Undo" : "Cancel"}
          </button>
        )}
        <button disabled={saving || !changed} className="rounded-lg border border-line px-3 py-1 text-xs hover:bg-selected disabled:opacity-40">
          Save
        </button>
      </div>
      {error && <p role="alert" className="mt-3 text-red">{error}</p>}
      {role && WHY[role.standing] && <p className="mt-3 border-l-2 border-yellow pl-2.5">{WHY[role.standing]}</p>}
      <Field name="Name">
        <input value={draft.name} onChange={(e) => set({ name: e.target.value })} required maxLength={60} className={FIELD} />
      </Field>
      <Field name="Model">
        <select value={draft.model} onChange={(e) => set({ model: e.target.value })} className={`${FIELD} cursor-pointer`}>
          <option value="inherit">the one of the conversation</option>
          {known.map((m) => (
            <option key={m.id} value={m.id}>
              {m.label} · {m.group}
            </option>
          ))}
          {draft.model !== "inherit" && !known.some((m) => m.id === draft.model) && <option value={draft.model}>{draft.model}</option>}
        </select>
      </Field>
      <Field name="What it is for">
        <textarea value={draft.description} onChange={(e) => set({ description: e.target.value })} rows={3} placeholder="The orchestrator reads this to choose who does what" className={`${FIELD} resize-y`} />
      </Field>
      <fieldset className="mt-4">
        <legend className="mb-1 font-bold text-white">May</legend>
        {MAY.map(([word, what]) => (
          <label key={word} className="flex items-center gap-2 py-0.5">
            <input type="checkbox" checked={word === "read" || draft.can.includes(word)} disabled={word === "read"} onChange={(e) => set({ can: e.target.checked ? [...draft.can, word] : draft.can.filter((c) => c !== word) })} className="accent-accent" />
            {word} <span className="text-dim">{what}</span>
          </label>
        ))}
      </fieldset>
      <Field name="Time limit, in minutes">
        <input type="number" min={1} max={600} required value={draft.minutes || ""} onChange={(e) => set({ minutes: Math.floor(e.target.valueAsNumber) || 0 })} title="At work: the time it waits for you does not count" className={`${FIELD} w-28`} />
      </Field>
      <Field name="What it is told">
        <textarea value={draft.prompt} onChange={(e) => set({ prompt: e.target.value })} rows={10} className={`${FIELD} resize-y`} />
      </Field>
      {role && <p className="mt-4 text-xs break-all text-dim">{role.path}</p>}
    </form>
  );
}
