/** The pages of the window and the address between them. Small on purpose: a few pages, and the browser's own history. */
import { Activity, type AnchorHTMLAttributes, type ComponentType, createContext, type MouseEvent, useContext, useMemo, useState, useSyncExternalStore } from "react";

const CHANGED = "phx:address";
const subscribe = (tell: () => void) => {
  for (const e of ["popstate", CHANGED]) window.addEventListener(e, tell);
  return () => {
    for (const e of ["popstate", CHANGED]) window.removeEventListener(e, tell);
  };
};
const address = () => window.location.pathname + window.location.search;

export function push(to: string) {
  if (to !== address()) window.history.pushState(null, "", to);
  window.dispatchEvent(new Event(CHANGED));
}
/** The same step of the history: turning the page of a book is not one more to go back through. */
export function replace(to: string) {
  window.history.replaceState(null, "", to);
  window.dispatchEvent(new Event(CHANGED));
}

/** The address of the page that reads it: one left behind keeps its own. */
const Search = createContext("");
export function useSearchParams() {
  const search = useContext(Search);
  return useMemo(() => new URLSearchParams(search), [search]);
}

export function Link({ href, ...rest }: AnchorHTMLAttributes<HTMLAnchorElement> & { href: string }) {
  const onClick = (e: MouseEvent) => {
    if (e.button || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    push(href);
  };
  return <a href={href} {...rest} onClick={onClick} />;
}

/** Shows the page of the address. Those already seen stay, hidden, so coming back finds them as they were. */
export function Pages({ pages }: { pages: Record<string, ComponentType> }) {
  const url = new URL(useSyncExternalStore(subscribe, address), window.location.origin);
  const path = url.pathname in pages ? url.pathname : "/";
  const [seen, setSeen] = useState<Record<string, string>>({});
  if (seen[path] !== url.search) setSeen({ ...seen, [path]: url.search });
  return Object.entries(seen).map(([name, search]) => {
    const Page = pages[name]!;
    return (
      <Activity key={name} mode={name === path ? "visible" : "hidden"}>
        <Search value={search}>
          <Page />
        </Search>
      </Activity>
    );
  });
}
