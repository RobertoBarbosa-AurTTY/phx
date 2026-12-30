import { useState } from "react";
import { Learned } from "./learned";
import { Maps } from "./maps";

/** What the machine learned: the list on one side, the maps on the other. */
export function MemoryPanel() {
  // A memory corrected or thrown away in the list draws the maps again.
  const [version, setVersion] = useState(0);
  return (
    <main className="min-h-0 flex-1 overflow-y-auto p-4">
      <h1 className="sr-only">Memória</h1>
      <div className="grid min-h-full gap-4 xl:h-full xl:min-h-[36rem] xl:grid-cols-[30rem_minmax(0,1fr)] xl:grid-rows-[minmax(0,1fr)]">
        <Learned version={version} onChange={() => setVersion((v) => v + 1)} />
        <Maps version={version} />
      </div>
    </main>
  );
}
