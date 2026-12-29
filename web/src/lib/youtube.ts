/** The video a link points to, when it is a YouTube video: its id and the second to start at. */
export function youtube(link: string): { id: string; start: number } | undefined {
  if (!URL.canParse(link)) return;
  const url = new URL(link);
  if (url.protocol !== "https:" && url.protocol !== "http:") return;
  const host = url.hostname.replace(/^(www|m)\./, "");
  const path = /^\/(?:embed|shorts|live)\/([^/]+)/.exec(url.pathname)?.[1];
  const id =
    host === "youtu.be" ? url.pathname.slice(1)
    : host === "youtube.com" || host === "youtube-nocookie.com" ? (url.pathname === "/watch" ? url.searchParams.get("v") : path)
    : undefined;
  if (!id || !/^[\w-]{11}$/.test(id)) return;
  // `t` comes as 90, 90s or 1h2m3s.
  const [, h, m, s] = /^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s?)?$/.exec(url.searchParams.get("t") ?? url.searchParams.get("start") ?? "") ?? [];
  return { id, start: Number(h ?? 0) * 3600 + Number(m ?? 0) * 60 + Number(s ?? 0) };
}
