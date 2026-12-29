/** The link that points one conversation at another: phx://conversation/<session id>. */
const ID = "(?:grok:)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";
const LINK = new RegExp(`phx://conversation/(${ID})`, "g");

export const isSessionId = (id: unknown): id is string => typeof id === "string" && new RegExp(`^${ID}$`).test(id);
export const referenceLink = (id: string) => `phx://conversation/${id}`;
/** Ids of the conversations a text points at, each once. */
export const referencesIn = (text: string) => [...new Set([...text.matchAll(LINK)].map((m) => m[1]!))];
