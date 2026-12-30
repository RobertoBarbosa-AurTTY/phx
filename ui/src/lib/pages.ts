/** The pages of the quick access at the top, in order. */
export const PAGES = [
  { href: "/", name: "chat" },
  { href: "/memory", name: "memory" },
  { href: "/architecture", name: "architecture" },
  { href: "/studio", name: "studio" },
  { href: "/security", name: "security" },
  { href: "/codegraph", name: "codegraph" },
  { href: "/agentops", name: "agentops" },
  { href: "/codetrust", name: "codetrust" },
] as const;
export type PageHref = (typeof PAGES)[number]["href"];
