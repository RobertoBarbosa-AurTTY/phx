"use client";

import { useEffect, useRef } from "react";
import { Icon } from "../icons";
import type { VoiceState } from "./use-voice";

const NAMES: Record<VoiceState, string> = { off: "", idle: "standby", listening: "ouvindo", thinking: "processando", speaking: "transmitindo" };
const TAU = Math.PI * 2;

interface Props {
  state: VoiceState;
  muted: boolean;
  line: string;
  level: React.RefObject<number>;
  grok: boolean;
  onMute: () => void;
}

/** The voice mode fills the chat column: a core of rings that answers to whoever is speaking. */
export function VoicePanel({ state, muted, line, level, grok, onMute }: Props) {
  const panel = useRef<HTMLElement>(null);
  const flashed = useRef(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const meter = useRef<HTMLPreElement>(null);
  const current = useRef(state);
  current.current = state;

  useEffect(() => {
    const cv = canvas.current!;
    const g = cv.getContext("2d")!;
    let frame = 0;
    let shown = 0.07;
    const draw = (t: number) => {
      frame = requestAnimationFrame(draw);
      const { clientWidth: w, clientHeight: h } = cv;
      if (!w || !h) return;
      const d = devicePixelRatio;
      if (cv.width !== Math.round(w * d) || cv.height !== Math.round(h * d)) [cv.width, cv.height] = [Math.round(w * d), Math.round(h * d)];
      g.setTransform(d, 0, 0, d, 0, 0);
      g.clearRect(0, 0, w, h);
      const s = t / 1000;
      const css = getComputedStyle(panel.current!);
      const a = css.getPropertyValue("--a").trim();
      const b = css.getPropertyValue("--b").trim();
      const target = current.current === "thinking" ? 0.2 : Math.max(0.07, level.current);
      shown += (target - shown) * 0.25;
      const [cx, cy, R, spin] = [w / 2, h / 2, h * 0.33, current.current === "thinking" ? 3.5 : 1];
      const line = (x1: number, y1: number, x2: number, y2: number, color: string, width: number) => {
        g.strokeStyle = g.shadowColor = color;
        g.lineWidth = width;
        g.beginPath();
        g.moveTo(x1, y1);
        g.lineTo(x2, y2);
        g.stroke();
      };
      const arc = (r: number, from: number, length: number, width: number, color: string) => {
        g.strokeStyle = g.shadowColor = color;
        g.lineWidth = width;
        g.beginPath();
        g.arc(cx, cy, r, from, from + length);
        g.stroke();
      };
      g.shadowBlur = 8;
      for (let i = 0; i < 72; i++) {
        const an = (i / 72) * TAU;
        const len = 2 + Math.abs(Math.sin(i * 0.7 + s * 6) * Math.sin(i * 0.23 - s * 3.3)) * shown * R * 0.55;
        const [x, y] = [Math.cos(an), Math.sin(an)];
        line(cx + x * (R + 6), cy + y * (R + 6), cx + x * (R + 6 + len), cy + y * (R + 6 + len), i % 2 ? a : b, 2.5);
      }
      for (let i = 0; i < 60 && R * 1.9 + i * 7 < w / 2; i++) {
        const off = R * 1.9 + i * 7;
        const len = 2 + Math.abs(Math.sin(i * 0.55 - s * 8)) * shown * 42 * (1 - i / 60);
        g.globalAlpha = 1 - i / 60;
        line(cx + off, cy - len, cx + off, cy + len, a, 2);
        line(cx - off, cy - len, cx - off, cy + len, a, 2);
      }
      g.globalAlpha = 1;
      for (let k = 0; k < 3; k++) arc(R - 4, s * 0.5 * spin + (k * TAU) / 3, 1.5, 2.5, a);
      for (let k = 0; k < 4; k++) arc(R - 12, -s * 0.9 * spin + (k * TAU) / 4, 0.9, 1.2, b);
      const hex = R * (0.32 + shown * 0.14);
      for (const [color, off] of [[a, -3], [b, 3]] as const) {
        g.shadowBlur = 16;
        g.strokeStyle = g.shadowColor = color;
        g.lineWidth = 1.6;
        g.beginPath();
        for (let i = 0; i <= 6; i++) {
          const an = (i * TAU) / 6 + s * 0.6 * spin;
          g[i ? "lineTo" : "moveTo"](cx + off * shown + Math.cos(an) * hex, cy + Math.sin(an) * hex);
        }
        g.stroke();
      }
      g.shadowBlur = 0;
      const bars = Math.round(shown * 14);
      meter.current!.textContent = `GAIN ${String(Math.round(shown * 100)).padStart(3, "0")}%\n${"▮".repeat(bars)}${"▯".repeat(14 - bars)}`;
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, [level]);

  // The first value is just opening the mode. After that, mute and release each flash once.
  useEffect(() => {
    const el = panel.current;
    if (!el) return;
    if (!flashed.current) {
      flashed.current = true;
      return;
    }
    el.animate(
      muted
        ? [{ filter: "brightness(1.5)" }, { filter: "brightness(0.55)" }, { filter: "none" }]
        : [{ filter: "brightness(1.7)" }, { filter: "none" }],
      { duration: muted ? 280 : 180 },
    );
  }, [muted]);

  return (
    <section ref={panel} aria-label="Modo voz" className={`voice ${grok ? "voice-grok" : ""} ${muted ? "voice-muted" : ""}`}>
      <div className="voice-in">
        <pre aria-hidden className="voice-hud left-7">{"SYS  :: VOICE_LINK\nLANG :: PT-BR"}</pre>
        <pre ref={meter} aria-hidden className="voice-hud voice-meter right-4 text-right" />
        <div className="relative min-h-0 w-full flex-1">
          <canvas ref={canvas} aria-hidden className="absolute inset-0 size-full" />
        </div>
        <p role="status" className="voice-state">{muted ? "mudo" : NAMES[state]}</p>
        <p className="voice-line" title={line}>{line}</p>
        <div className="relative z-10 flex items-center">
          <span className="voice-glow">
            <button onClick={onMute} aria-pressed={muted} aria-label={muted ? "Liberar o microfone" : "Bloquear o microfone"} title={muted ? "Liberar" : "Bloquear"} className="voice-hex voice-talk">
              <Icon name={muted ? "micOff" : "mic"} className="size-6" />
            </button>
          </span>
        </div>
      </div>
    </section>
  );
}
