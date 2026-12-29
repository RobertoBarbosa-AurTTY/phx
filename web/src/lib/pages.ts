/** The pages of the quick access at the top, in order. */
export const PAGES = [
  { href: "/", name: "chat" },
  { href: "/learning", name: "learning" },
  { href: "/architecture", name: "architecture" },
  { href: "/studio", name: "studio" },
  { href: "/security", name: "security" },
] as const;
export type PageHref = (typeof PAGES)[number]["href"];
