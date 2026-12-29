"use client";

import { useEffect, useState } from "react";

/** The same animation as phx in the terminal (src/ui/app/commands.ts and its 120 ms clock). */
const FRAMES = ["·", "✢", "✳", "✶", "✻", "✽", "✻", "✶", "✳", "✢"];

export function Spinner() {
  const [frame, setFrame] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setFrame((f) => (f + 1) % FRAMES.length), 120);
    return () => clearInterval(timer);
  }, []);
  return (
    <span aria-hidden className="inline-block w-4 shrink-0 text-center text-base leading-none text-accent">
      {FRAMES[frame]}
    </span>
  );
}
