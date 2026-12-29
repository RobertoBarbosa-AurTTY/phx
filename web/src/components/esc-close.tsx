/** The "ESC close" of every window: change it here and it changes in all of them. Inside a `<dialog>`, it closes it. */
export function EscClose({ className }: { className?: string }) {
  return (
    <form method="dialog" className={className}>
      <button className="rounded px-2 py-1 text-xs whitespace-nowrap text-dim hover:bg-selected hover:text-text">
        <kbd className="bg-accent px-1 font-bold text-text">ESC</kbd> close
      </button>
    </form>
  );
}
