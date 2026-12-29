import { type Book, imageUrl } from "@/lib/library";
import { Icon } from "../icons";

/** Every book by its cover. One already read opens where it was left. */
export function Shelf({ books, read, onOpen }: { books: Book[]; read: Record<string, number>; onOpen: (slug: string, page: number) => void }) {
  return (
    <ul className="mt-6 grid grid-cols-2 gap-x-5 gap-y-7 sm:grid-cols-3 lg:grid-cols-5">
      {books.map((b) => {
        const at = Math.min(b.pages, read[b.slug] ?? 1);
        return (
          <li key={b.slug}>
            <button onClick={() => onOpen(b.slug, at)} className="group block w-full text-left">
              <span className="relative grid aspect-[3/4] place-items-center overflow-hidden rounded-box border border-line bg-panel transition-colors group-hover:border-accent">
                <Icon name="book" className="size-8 text-line" />
                {b.pdf && (
                  // eslint-disable-next-line @next/next/no-img-element -- drawn by our own route, already in the right size
                  <img src={imageUrl(b, 1, "cover")} alt="" loading="lazy" className="absolute inset-0 size-full object-cover object-top opacity-85 transition-opacity group-hover:opacity-100" />
                )}
                {at > 1 && (
                  <span className="absolute inset-x-0 bottom-0 h-1 bg-bg/70">
                    <span className="block h-full bg-accent" style={{ width: `${(at / b.pages) * 100}%` }} />
                  </span>
                )}
              </span>
              <span className="mt-2.5 block font-bold text-white">{b.title}</span>
              {b.author && <span className="mt-0.5 block text-xs text-dim">{b.author}</span>}
              <span className={`mt-1 block text-xs ${at > 1 ? "text-accent" : "text-dim"}`}>{at > 1 ? `continuar na página ${at} de ${b.pages}` : `${b.pages} páginas`}</span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
