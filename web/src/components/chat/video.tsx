"use client";

import { type ReactNode, useEffect, useRef, useState } from "react";

const PLAYER = "https://www.youtube-nocookie.com";
/** YouTube picks the quality by the player's size (it takes no request for one): 4K, shrunk to fit. */
const WIDTH = 3840;
const HEIGHT = 2160;
const RATES = [1, 1.25, 1.5, 1.75, 2];
/** The author's end cards sit over the last 20 s of videos of 25 s or more. */
const inEndCards = (time: number, duration: number) => duration >= 25 && time >= duration - 20;
const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
const START = { playerState: -1, currentTime: 0, duration: 0, playbackRate: 1 };

/**
 * A YouTube link of an answer, played in place with no way to other videos: the player takes no click
 * or key (phx draws the controls), and it is covered whenever YouTube would suggest something: paused,
 * in the end cards and after the end. Nothing is asked of YouTube before the first click.
 * Spans, because a link sits inside a paragraph.
 */
export function Video({ id, start, children }: { id: string; start: number; children: ReactNode }) {
  const [state, setState] = useState<"off" | "on" | "ended">("off");
  const [player, setPlayer] = useState(START);
  const frame = useRef<HTMLIFrameElement>(null);
  const box = useRef<HTMLSpanElement>(null);
  const [scale, setScale] = useState(0);
  useEffect(() => {
    if (state !== "on" || !box.current) return;
    const watch = new ResizeObserver(([entry]) => setScale(entry!.contentRect.width / WIDTH));
    watch.observe(box.current);
    return () => watch.disconnect();
  }, [state]);
  const post = (message: object) => frame.current?.contentWindow?.postMessage(JSON.stringify(message), PLAYER);
  const command = (func: string, ...args: unknown[]) => post({ event: "command", func, args });

  useEffect(() => {
    if (state !== "on") return;
    // Asks the player to report its state, until it first answers.
    const ask = setInterval(() => post({ event: "listening", id, channel: "widget" }), 250);
    const hear = (e: MessageEvent) => {
      if (e.origin !== PLAYER || e.source !== frame.current?.contentWindow || typeof e.data !== "string") return;
      let info: Partial<typeof START> | undefined;
      try {
        info = JSON.parse(e.data).info;
      } catch {
        return; // not a message of the player
      }
      if (!info) return;
      clearInterval(ask);
      if (info.playerState === 0) return setState("ended");
      // Each report carries only what changed.
      setPlayer((old) => ({ ...old, ...info }));
    };
    window.addEventListener("message", hear);
    return () => {
      clearInterval(ask);
      window.removeEventListener("message", hear);
    };
  }, [state, id]);

  const { playerState, currentTime, duration, playbackRate } = player;
  const playing = playerState === 1 || playerState === 3;
  const covered = !playing || inEndCards(currentTime, duration);
  const toggle = () => command(playing ? "pauseVideo" : "playVideo");
  const seek = (to: number) => command("seekTo", Math.max(0, to), true);
  const act = "rounded px-2 py-1 hover:bg-selected hover:text-white";

  return (
    // As wide as the bubble, but never so tall that the controls leave the screen.
    <span className="mx-auto my-3 block w-full overflow-hidden rounded-box border border-line bg-bg" style={{ maxWidth: "calc(75vh * 16 / 9)" }}>
      <span className="block border-b border-line px-3 py-1.5 text-white">{children}</span>
      {state === "on" ? (
        <>
          <span ref={box} className="relative block aspect-video w-full overflow-hidden">
            <iframe
              ref={frame}
              title="YouTube video"
              className="pointer-events-none absolute top-0 left-0 origin-top-left border-0"
              style={{ width: WIDTH, height: HEIGHT, transform: `scale(${scale})` }}
              inert
              src={`${PLAYER}/embed/${id}?autoplay=1&rel=0&enablejsapi=1&controls=0&disablekb=1&fs=0&iv_load_policy=3&start=${start}`}
              allow="autoplay; encrypted-media"
              // No allow-popups: nothing in the player opens a window.
              sandbox="allow-scripts allow-same-origin allow-presentation"
              referrerPolicy="strict-origin-when-cross-origin"
            />
            <button onClick={toggle} aria-label={playing ? "pausar" : "continuar"} className={`absolute inset-0 flex items-center justify-center ${covered ? "bg-bg text-dim" : ""}`}>
              {covered && (playerState === 2 ? "pausado · clique para continuar" : playing ? "fim do vídeo · só o áudio" : "carregando… · clique se não começar")}
            </button>
          </span>
          <span className="flex items-center gap-1 border-t border-line px-2 py-1 text-sm text-dim">
            <button onClick={toggle} className={act}>{playing ? "pausar" : "tocar"}</button>
            <button onClick={() => seek(currentTime - 10)} className={act}>−10s</button>
            <button onClick={() => seek(currentTime + 10)} className={act}>+10s</button>
            <input type="range" aria-label="posição do vídeo" min={0} max={duration || 1} value={currentTime} onChange={(e) => seek(Number(e.target.value))} className="min-w-0 flex-1" />
            <span className="tabular-nums">{clock(currentTime)} / {clock(duration)}</span>
            <button onClick={() => command("setPlaybackRate", RATES[(RATES.indexOf(playbackRate) + 1) % RATES.length])} title="velocidade" className={act}>
              {playbackRate}×
            </button>
          </span>
        </>
      ) : (
        <button
          onClick={() => {
            setPlayer(START);
            setState("on");
          }}
          className="flex aspect-video w-full items-center justify-center text-dim hover:bg-selected hover:text-white"
        >
          {state === "ended" ? "✓ vídeo terminado · ver de novo" : "▶ assistir aqui"}
        </button>
      )}
    </span>
  );
}
