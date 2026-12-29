/** What the MCPs apply to everything they send out: phx's redact() plus the rules below. */
import { homedir } from "node:os";
import { redact } from "../src/lib/redact.js";

// redact() covers secrets, personal data and the user's own terms; these go only here, because a chat needs them to work.
const EXTRA_RULES: [RegExp, string][] = [
  [/\bnvapi-[\w-]{20,}/g, "‹KEY›"],
  [/\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/g, "‹IP›"],
  [/\b(\w*(?:password|passwd|secret|senha|token|api_?key)\w*\s*[:=]\s*)["']?[^\s"',;‹]{3,}["']?/gi, "$1‹SECRET›"], // ORACLE_PASSWORD=…
  [/\b(?:\d{3}\.?\d{3}\.?\d{3}-?\d{2}|\d{2}\.?\d{3}\.?\d{3}\/?\d{4}-?\d{2})\b/g, "‹DOC›"], // unmasked CPF/CNPJ
  [/\b\d{44}\b/g, "‹NFE_KEY›"],
  [/(\/home\/|\/mnt\/c\/Users\/)[^/\s]+/g, "$1‹USER›"],
];

/** Masks `text` before it leaves the machine; `project` is the folder whose .env values are masked too. */
export function mask(text: string, project?: string): string {
  let out = redact(text, project ?? homedir()).text;
  for (const [re, to] of EXTRA_RULES) out = out.replace(re, to);
  return out;
}
