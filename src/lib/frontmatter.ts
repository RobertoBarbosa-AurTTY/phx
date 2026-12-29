/** Splits a note into its `---` header (keys in lowercase, values without quotes) and its body; undefined without a header. */
export function readFrontmatter(text: string): { meta: Record<string, string>; body: string } | undefined {
  const m = text.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/);
  if (!m) return undefined;
  const meta: Record<string, string> = {};
  for (const line of m[1]!.split(/\r?\n/)) {
    const kv = line.match(/^\s*([\w-]+)\s*:\s*(.*?)\s*$/);
    if (kv) meta[kv[1]!.toLowerCase()] = kv[2]!.replace(/^["']|["']$/g, "");
  }
  return { meta, body: m[2]! };
}
