/**
 * For the agent, bundled into one file that phx carries (`npm run tools`): `node architecture.cjs check <project>` says what to fix in docs/ and writes the text made from it;
 * `node architecture.cjs screen <project> <id>` describes one screen as it is drawn in the studio now.
 */
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { FILES, GENERATED, KINDS, PLACE_FIELDS, overlap, parse, questions, toMarkdown, wrongBox } from "../src/lib/architecture";
import { checkDesign, problemLines } from "../../studio/lib/check";
import { buildPrompt } from "../../studio/lib/prompt";
import type { Doc } from "../../studio/lib/tokens";
import { estimatedWidths } from "../../studio/lib/widths";

const [what, project = ".", screen] = process.argv.slice(2);
const docs = (file: string) => join(project, "docs", file);
const read = (...names: string[]) => {
  const found = names.map(docs).find((f) => existsSync(f));
  return found && readFileSync(found, "utf8");
};
function design(): { doc?: Doc; problems: string[] } | undefined {
  const text = read(FILES.screens, "telas.json"); // the old name
  if (text === undefined) return undefined;
  try {
    const value: unknown = JSON.parse(text);
    const { errors, warnings } = checkDesign(value);
    return { doc: errors.length ? undefined : (value as Doc), problems: problemLines([...errors, ...warnings]) };
  } catch (error) {
    return { problems: [`it is not valid JSON: ${error instanceof Error ? error.message : error}`] };
  }
}

if (what === "check") {
  const text = read(FILES.architecture);
  const { doc, problems: broken } = text === undefined ? { doc: undefined, problems: ["it is missing"] } : parse(text);
  const problems = broken.map((p) => `docs/${FILES.architecture}: ${p}`);
  doc?.cards.forEach((a, i) => doc.cards.slice(i + 1).forEach((b) => overlap(a, b) && problems.push(`docs/${FILES.architecture}: "${a.id}" and "${b.id}" are on top of each other; change x or y`)));
  for (const c of doc?.cards ?? []) {
    const p = wrongBox(c, doc!);
    if (p) problems.push(`docs/${FILES.architecture}: "${c.id}" is drawn inside the box of "${p.id}" and does not run there; move it out`);
  }
  problems.push(...(design()?.problems ?? []).map((p) => `docs/${FILES.screens}: ${p}`));
  if (doc) writeFileSync(docs(GENERATED), toMarkdown(doc));
  const open = doc ? questions(doc) : [];
  console.log(problems.length ? `${problems.length} to fix:\n${problems.map((p) => `- ${p.replace(/^- /, "")}`).join("\n")}` : `All ok.${open.length ? `\nLeft for the user to decide:\n${open.map((q) => `- ${q.about}: ${q.text}`).join("\n")}` : ""}`);
  process.exitCode = problems.length ? 1 : 0;
} else if (what === "options") {
  const line = (f: { key: string; options: string[]; many?: boolean }) => `  ${f.key}${f.many ? " (a list)" : ""}: ${f.options.join(" | ") || "free text"}`;
  for (const [kind, { fields }] of Object.entries(KINDS)) console.log(`${kind}\n${fields.map(line).join("\n")}`);
  console.log(`a place\n${PLACE_FIELDS.map(line).join("\n")}`);
} else if (what === "screen" && screen) {
  const { doc, problems } = design() ?? { problems: ["this project has no screens"] };
  if (!doc) throw new Error(problems.join("\n"));
  if (!doc.frames.some((f) => f.id === screen)) throw new Error(`There is no screen ${screen}. There are: ${doc.frames.map((f) => f.id).join(", ")}`);
  console.log(buildPrompt({ ...doc, frame: "phone" }, estimatedWidths(doc.groups, doc.theme), screen, "en"));
} else {
  console.log("use: architecture.cjs check <project> | architecture.cjs screen <project> <screen id>");
  process.exitCode = 2;
}
