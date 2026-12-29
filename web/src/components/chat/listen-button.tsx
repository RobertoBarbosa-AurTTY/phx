"use client";

import { useEffect, useRef, useState } from "react";
import { sentences } from "@/lib/speech";
import { Icon } from "../icons";

/** Small pieces are ready sooner. The first is one sentence, so the sound starts at once. */
const PIECE = 300;

/** Only one answer is read at a time: starting one stops the other. */
let silence: (() => void) | undefined;

function pieces(markdown: string): string[] {
  return sentences(markdown, true).reduce<string[]>((all, s) => {
    const last = all.at(-1);
    if (all.length > 1 && last !== undefined && last.length + s.length < PIECE) all[all.length - 1] = `${last} ${s}`;
    else all.push(s);
    return all;
  }, []);
}

async function synthesize(text: string, context: AudioContext, signal: AbortSignal) {
  const res = await fetch("/api/voice", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ op: "tts", text }), signal });
  const reply = (await res.json()) as { audio?: string; error?: string };
  if (!res.ok || !reply.audio) throw new Error(reply.error);
  return context.decodeAudioData(Uint8Array.from(atob(reply.audio), (c) => c.charCodeAt(0)).buffer);
}

export function ListenButton({ text }: { text: string }) {
  const [state, setState] = useState<"off" | "loading" | "playing">("off");
  const [problem, setProblem] = useState("");
  const stop = useRef<() => void>(undefined);
  useEffect(() => () => stop.current?.(), []);

  const play = async () => {
    silence?.();
    const context = new AudioContext();
    const abort = new AbortController();
    const end = () => {
      if (abort.signal.aborted) return;
      abort.abort();
      void context.close();
      setState("off");
    };
    stop.current = silence = end;
    setProblem("");
    setState("loading");
    try {
      const parts = pieces(text);
      // The next piece is prepared while this one plays.
      const prepare = (i: number) => {
        if (i >= parts.length) return;
        const audio = synthesize(parts[i]!, context, abort.signal);
        audio.catch(() => {}); // handled when its turn comes
        return audio;
      };
      let next = prepare(0);
      for (let i = 0; next; i++) {
        const buffer = await next;
        if (abort.signal.aborted) return;
        next = prepare(i + 1);
        const source = context.createBufferSource();
        source.buffer = buffer;
        source.connect(context.destination);
        setState("playing");
        const done = new Promise((r) => (source.onended = r));
        source.start();
        await done;
        if (abort.signal.aborted) return;
        if (next) setState("loading");
      }
    } catch (error) {
      if (abort.signal.aborted) return;
      console.error("voice:", error);
      setProblem((error as Error).message || "Não consegui gerar o áudio.");
    }
    end();
  };

  const label = problem || (state === "off" ? "Listen to the answer" : "Stop the audio");
  return (
    <button onClick={() => (state === "off" ? void play() : stop.current?.())} aria-label={label} title={label} className="group rounded p-1 hover:bg-selected">
      <Icon
        name={state === "loading" ? "loading" : state === "playing" ? "stop" : "volume"}
        glow={state === "off" && !problem ? "accent" : undefined}
        className={`size-3.5 ${state === "loading" ? "animate-spin text-accent motion-reduce:animate-none" : state === "playing" ? "text-accent" : problem ? "text-red" : ""}`}
      />
    </button>
  );
}
