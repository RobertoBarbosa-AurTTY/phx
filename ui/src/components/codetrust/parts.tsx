import { type Finding, ISOLATION, type Isolation, type Item, type StageState, type Verdict } from "@/lib/codetrust";
import { Icon } from "../icons";

type Look = readonly [Parameters<typeof Icon>[0]["name"], string, string];
const STATE: Record<StageState | "running", Look> = {
  running: ["loading", "animate-spin text-blue motion-reduce:animate-none", "running"],
  verified: ["done", "text-green", "verified"],
  warnings: ["warning", "text-yellow", "warnings"],
  failed: ["close", "text-red", "failed"],
  not_verified: ["minus", "text-yellow", "not verified"],
  not_applicable: ["minus", "text-dim", "not applicable"],
};
const VERDICT: Record<Verdict, Look> = {
  approved: ["done", "text-green", "approved"],
  approved_with_warnings: ["warning", "text-yellow", "approved with warnings"],
  incomplete: ["minus", "text-yellow", "incomplete"],
  rejected: ["close", "text-red", "rejected"],
};
const ITEM: Record<Item["state"], Look> = {
  delivered: ["done", "text-green", "delivered"],
  partial: ["warning", "text-yellow", "half done"],
  missing: ["close", "text-red", "missing"],
  not_verified: ["minus", "text-yellow", "not verified"],
};
export const verdictWord = (v: Verdict) => VERDICT[v][2];

const Shown = ({ look: [icon, color, word] }: { look: Look }) => (
  <span className={`inline-flex max-w-full items-center gap-1.5 ${color.replace(/animate\S*/g, "")}`}>
    <Icon name={icon} className={`size-3.5 shrink-0 ${color}`} />
    <span className="truncate">{word}</span>
  </span>
);
export const StageMark = ({ state }: { state: StageState | "running" }) => <Shown look={STATE[state]} />;
export const ItemMark = ({ state }: { state: Item["state"] }) => <Shown look={ITEM[state]} />;
const WALLS: Record<Isolation, string> = { on: "text-green", net: "text-yellow", off: "text-red" };
/** Whether the commands could reach the files of the user and the network. */
export const IsolationMark = ({ of }: { of: Isolation }) => <span className={`text-xs ${WALLS[of]}`}>{ISOLATION[of]}</span>;
export const VerdictMark = ({ verdict }: { verdict: Verdict }) => <Shown look={VERDICT[verdict]} />;

const SEVERITY: Record<Finding["severity"], string> = { high: "text-red", medium: "text-yellow", low: "text-dim" };
export const Severity = ({ of }: { of: Finding["severity"] }) => <span className={SEVERITY[of]}>{of}</span>;

export const took = (ms: number) => (ms < 1000 ? `${(ms / 1000).toFixed(1)}s` : ms < 60_000 ? `${Math.round(ms / 1000)}s` : `${Math.floor(ms / 60_000)}m ${String(Math.round((ms % 60_000) / 1000)).padStart(2, "0")}s`);
export const HEADS = "border-b border-line text-xs text-dim [&>th]:px-2.5 [&>th]:pb-1.5 [&>th]:font-normal";
export const SIDE = "w-[400px] shrink-0 overflow-y-auto border-l border-line bg-panel p-5 text-[13px]";
export const BUTTON = "rounded-lg border border-line px-3 py-1 text-xs whitespace-nowrap hover:bg-selected disabled:opacity-50";
