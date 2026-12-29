/** The `---` block at the top of an agent's .md, edited line by line: what the form does not know stays as it was. */
const BLOCK = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/;
const lineOf = (key: string) => new RegExp(`^\\s*${key}\\s*:[ \\t]?(.*)$`, "i");

export function splitFile(text: string): { head: string; body: string } {
  const head = text.match(BLOCK)?.[0] ?? "";
  return { head, body: text.slice(head.length) };
}

export function withBody(text: string, body: string): string {
  const { head } = splitFile(text);
  return head && !head.endsWith("\n") && body ? `${head}\n${body}` : head + body;
}

/** As it is written, spaces and quotes included: it feeds a text field while someone types. */
export function getMeta(text: string, key: string): string {
  const lines = text.match(BLOCK)?.[1]!.split(/\r?\n/) ?? [];
  // phx keeps the last one when a key is repeated.
  return lines.map((l) => l.match(lineOf(key))?.[1]).findLast((v) => v !== undefined) ?? "";
}

/** undefined takes the line out. */
export function setMeta(text: string, key: string, value: string | undefined): string {
  const { head, body } = splitFile(text);
  const lines = head ? text.match(BLOCK)![1]!.split(/\r?\n/) : [];
  const at = lines.findLastIndex((l) => lineOf(key).test(l));
  if (value === undefined) {
    if (at < 0) return text;
    lines.splice(at, 1);
  } else if (at < 0) lines.push(`${key}: ${value}`);
  else lines[at] = `${key}: ${value}`;
  return `---\n${lines.join("\n")}\n---\n${body}`;
}
