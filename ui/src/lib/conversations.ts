export interface Conversation {
  id: string;
  agent: "claude" | "deepseek" | "grok";
  title: string;
  ago: string;
  archived: boolean;
  /** Set when it is of another folder than the tab's: that folder's name. */
  folder?: string;
  /** In a search: the text around what was found. */
  snippet?: string;
}
