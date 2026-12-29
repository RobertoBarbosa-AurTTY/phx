"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import type { Block } from "@/lib/engine";
import { encodeWav, progress, sentences, spoken } from "@/lib/speech";

export type VoiceState = "off" | "idle" | "listening" | "thinking" | "speaking";

const RATE = 16000;
/** Seconds: silence that ends a sentence, waiting for the first word, and the longest speech. */
const PAUSE = 1.2;
const PATIENCE = 8;
const LONGEST = 60;
/** Milliseconds of quiet, while an answer is being worked on, before saying something: the first time and after that. */
const FIRST_WAIT = 3000;
const NEXT_WAIT = 10_000;
const TAP = `registerProcessor("phx-tap", class extends AudioWorkletProcessor {
  process([input]) { if (input[0]) this.port.postMessage(input[0].slice()); return true; }
});`;

interface Props {
  tab?: string;
  busy: boolean;
  blocks: Block[];
  asking: boolean;
  tasks: { content: string; status: string }[];
  /** Sends the message; returns what went wrong. */
  send: (text: string) => Promise<string | undefined>;
}

/** What the voice mode has already seen of the conversation. */
interface Heard {
  /** Blocks that are not to be read: they were there before. */
  old: Set<string>;
  /** Of each block being read, how many sentences were said. */
  said: Map<string, number>;
  /** An answer is on its way or being written: what arrives now is read. */
  live: boolean;
  warned: boolean;
  /** Something was read since the microphone last opened: after it, listen again. */
  spoke: boolean;
}

async function call<T>(body: object): Promise<T> {
  const res = await fetch("/api/voice", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const reply = await res.json();
  if (!res.ok) throw new Error(reply.error);
  return reply as T;
}
const toBase64 = (bytes: Uint8Array) => {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
};
const rms = (s: ArrayLike<number>) => {
  let sum = 0;
  for (let i = 0; i < s.length; i++) sum += s[i]! * s[i]!;
  return Math.sqrt(sum / s.length);
};

export function useVoice(props: Props) {
  const [state, setState] = useState<VoiceState>("off");
  const [line, setLine] = useState("");
  /** 0 to 1, read by the drawing on each frame. */
  const level = useRef(0);
  const mutedRef = useRef(false);
  const [muted, setMuted] = useState(false);
  const now = useRef(props);
  now.current = props;
  const current = useRef<VoiceState>("off");
  const go = useCallback((s: VoiceState) => {
    current.current = s;
    level.current = 0;
    setState(s);
  }, []);

  /** Changes on every stop: what was started before it gives up. */
  const age = useRef(0);
  const mic = useRef<(send: boolean) => void>(undefined);
  const speaker = useRef<{ context: AudioContext; playing?: AudioBufferSourceNode; queue: Promise<void>; pending: number }>(undefined);
  const heard = useRef<Heard>(undefined);

  /** Silences everything: microphone, voice and the answer being followed. */
  const stop = useCallback(() => {
    age.current++;
    mic.current?.(false);
    const s = speaker.current;
    s?.playing?.stop();
    if (s) Object.assign(s, { queue: Promise.resolve(), pending: 0 });
  }, []);

  /** A short tone: down when the mic closes, up when it opens. */
  const blip = useCallback((openMic: boolean) => {
    const ctx = speaker.current?.context;
    if (!ctx) return;
    void ctx.resume();
    const nowAt = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(openMic ? 480 : 360, nowAt);
    osc.frequency.exponentialRampToValueAtTime(openMic ? 920 : 160, nowAt + 0.14);
    gain.gain.setValueAtTime(0.0001, nowAt);
    gain.gain.exponentialRampToValueAtTime(0.15, nowAt + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0001, nowAt + (openMic ? 0.18 : 0.26));
    osc.connect(gain).connect(ctx.destination);
    osc.start(nowAt);
    osc.stop(nowAt + 0.3);
  }, []);

  const listen = useCallback(async () => {
    stop();
    const mine = age.current;
    if (mutedRef.current) {
      setLine("microfone mudo");
      return go("idle");
    }
    if (now.current.busy) {
      setLine("O phx ainda está respondendo. Fale quando ele terminar.");
      return go("idle");
    }
    let stream: MediaStream | undefined;
    let context: AudioContext | undefined;
    const release = () => {
      stream?.getTracks().forEach((t) => t.stop());
      void context?.close();
    };
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
      context = new AudioContext({ sampleRate: RATE });
      const url = URL.createObjectURL(new Blob([TAP], { type: "text/javascript" }));
      await context.audioWorklet.addModule(url);
      URL.revokeObjectURL(url);
    } catch (error) {
      release();
      console.error("voice:", error);
      setLine("Não consegui usar o microfone. Verifique a permissão do navegador.");
      return go("idle");
    }
    if (mine !== age.current) return release();

    const chunks: Float32Array[] = [];
    let [time, quiet, floor, voiced] = [0, 0, 1, false];
    const tap = new AudioWorkletNode(context, "phx-tap");
    const finish = async (send: boolean) => {
      if (mic.current !== finish) return;
      mic.current = undefined;
      tap.port.onmessage = null;
      release();
      if (!send) return;
      if (!voiced) {
        setLine("Não ouvi nada. Aperte espaço para tentar de novo.");
        return go("idle");
      }
      go("thinking");
      setLine("transcrevendo…");
      try {
        const reply = await call<{ text: string }>({ op: "stt", audio: toBase64(encodeWav(chunks, RATE)) });
        if (mine !== age.current) return;
        const text = spoken(reply.text);
        if (!text) {
          setLine("Não entendi. Aperte espaço para tentar de novo.");
          return go("idle");
        }
        setLine("enviando…");
        if (heard.current) heard.current.live = true;
        const problem = await now.current.send(text);
        if (problem && mine === age.current) throw new Error(problem);
      } catch (error) {
        if (mine !== age.current) return;
        setLine((error as Error).message);
        go("idle");
      }
    };
    mic.current = finish;
    tap.port.onmessage = ({ data }: MessageEvent<Float32Array>) => {
      chunks.push(data);
      const loud = rms(data);
      const seconds = data.length / RATE;
      time += seconds;
      // The room's noise is the quietest so far; speech stands well above it.
      floor = Math.min(floor, Math.max(loud, 0.002));
      const speech = loud > Math.max(0.015, floor * 3);
      voiced ||= speech;
      quiet = speech ? 0 : quiet + seconds;
      level.current = Math.min(1, loud * 8);
      if ((voiced && quiet > PAUSE) || (!voiced && time > PATIENCE) || time > LONGEST) void finish(true);
    };
    context.createMediaStreamSource(stream).connect(tap);
    setLine("");
    go("listening");
  }, [go, stop]);

  /** After the last word: listens again if something was read, so the talk goes on. */
  const rest = useCallback(() => {
    const h = heard.current;
    if (!h || h.live || now.current.busy || speaker.current?.pending) return;
    if (!h.spoke) return;
    h.spoke = false;
    void listen();
  }, [listen]);

  const say = useCallback(
    (text: string) => {
      const s = speaker.current;
      if (!s) return;
      mic.current?.(false); // never records what it is saying
      void s.context.resume();
      const mine = age.current;
      // Each sentence is synthesized at once and played in order.
      const audio = call<{ audio: string }>({ op: "tts", text }).then((r) => s.context.decodeAudioData(Uint8Array.from(atob(r.audio), (c) => c.charCodeAt(0)).buffer));
      audio.catch(() => {});
      s.pending++;
      s.queue = s.queue.then(async () => {
        try {
          const buffer = await audio;
          if (mine !== age.current) return;
          const source = s.context.createBufferSource();
          const meter = s.context.createAnalyser();
          const samples = new Float32Array(meter.fftSize);
          source.buffer = buffer;
          source.connect(meter).connect(s.context.destination);
          s.playing = source;
          go("speaking");
          setLine("");
          let ended = false;
          const measure = () => {
            if (ended || mine !== age.current) return;
            meter.getFloatTimeDomainData(samples);
            level.current = Math.min(1, rms(samples) * 6);
            requestAnimationFrame(measure);
          };
          const done = new Promise((r) => (source.onended = r));
          source.start();
          measure();
          await done;
          ended = true;
        } catch (error) {
          console.error("voice:", error);
          if (mine === age.current) setLine((error as Error).message);
        }
        if (mine !== age.current) return;
        if (--s.pending === 0) {
          const waiting = now.current.busy;
          go(waiting ? "thinking" : "idle");
          if (waiting) setLine("");
          rest();
        }
      });
    },
    [go, rest],
  );

  // Reads every new answer while the mode is open, whether it was asked by voice or typed.
  const { blocks, busy, asking, tab } = props;
  useEffect(() => {
    const h = heard.current;
    if (!h) return;
    h.live ||= busy;
    // With nothing on its way, new blocks are another conversation being opened: not read.
    if (!h.live) return void blocks.forEach((b) => h.old.add(b.id));
    const fresh = blocks.filter((b) => !h.old.has(b.id));
    let answered = false;
    fresh.forEach((b, i) => {
      if (b.kind === "notice" && b.tone === "error") answered = true;
      if (b.kind !== "text") return;
      answered = true;
      // A block followed by another is complete, even while the answer goes on.
      const all = sentences(b.text, !busy || i < fresh.length - 1);
      for (const s of all.slice(h.said.get(b.id) ?? 0)) {
        h.spoke = true;
        say(s);
      }
      h.said.set(b.id, Math.max(all.length, h.said.get(b.id) ?? 0));
    });
    if (asking && !h.warned) say("Preciso da sua confirmação na tela.");
    h.warned = asking;
    // phx may look idle for a moment before the first word: only an answer ends the wait.
    if (!busy && answered) {
      h.live = false;
      rest();
    }
  }, [blocks, busy, asking, say, rest]);

  // No long silence: while the work goes on and nothing is being said, says what is being done.
  // Each phrase changes the state (speaking, then thinking), which starts the next wait.
  const filler = useRef("");
  useEffect(() => {
    if (!busy) filler.current = "";
    if (!busy || asking || (state !== "thinking" && state !== "idle")) return;
    const timer = setTimeout(
      () => {
        if (speaker.current?.pending) return;
        const text = progress(now.current.blocks, now.current.tasks);
        // The same step as last time: said as still going on.
        say(text === filler.current ? `Ainda no mesmo passo. ${text}` : text);
        filler.current = text;
      },
      filler.current ? NEXT_WAIT : FIRST_WAIT,
    );
    return () => clearTimeout(timer);
  }, [busy, asking, state, say]);

  const close = useCallback(() => {
    stop();
    mutedRef.current = false;
    setMuted(false);
    heard.current = undefined;
    void speaker.current?.context.close();
    speaker.current = undefined;
    setLine("");
    go("off");
  }, [go, stop]);

  const open = useCallback(() => {
    // Made on the click: browsers only let sound start from the user's hand.
    speaker.current ??= { context: new AudioContext(), queue: Promise.resolve(), pending: 0 };
    heard.current = { old: new Set(now.current.blocks.map((b) => b.id)), said: new Map(), live: false, warned: false, spoke: false };
    go("thinking");
    setLine("carregando as vozes…");
    const mine = age.current;
    call({ op: "warm" }).then(
      () => mine === age.current && void listen(),
      (error: Error) => {
        if (mine !== age.current) return;
        setLine(error.message);
        go("idle");
      },
    );
  }, [go, listen]);

  /** The big button and space: speak, send what was said, or cut the reading to speak. */
  const talk = useCallback(() => {
    if (mutedRef.current) {
      mutedRef.current = false;
      setMuted(false);
      blip(true);
      void listen();
      return;
    }
    if (current.current === "listening") mic.current?.(true);
    else if (current.current === "idle" || current.current === "speaking") void listen();
  }, [blip, listen]);

  /** Closes the mic without sending, or opens it again. Each way plays its own tone. */
  const mute = useCallback(() => {
    if (current.current === "off") return;
    if (mutedRef.current) {
      mutedRef.current = false;
      setMuted(false);
      blip(true);
      setLine("");
      if (!now.current.busy) void listen();
      return;
    }
    mutedRef.current = true;
    setMuted(true);
    mic.current?.(false);
    blip(false);
    setLine("microfone mudo");
    if (current.current === "listening") go("idle");
  }, [blip, go, listen]);

  // Another tab is another conversation.
  useEffect(() => close, [tab, close]);

  return { state, line, level, muted, open, close, talk, mute, toggle: () => (current.current === "off" ? open() : close()) };
}
