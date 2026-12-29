"use client";

import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { DRAFT } from "@/lib/draft";
import { PageFrame } from "../page-frame";

/** The studio's editor (studio/, built into public/m3), whole. The prompt copied there can go to the chat. */
export function M3() {
  const router = useRouter();
  const frame = useRef<HTMLIFrameElement>(null);
  const [prompt, setPrompt] = useState("");

  useEffect(() => {
    const onMessage = (e: MessageEvent<{ m3e?: string; text?: unknown }>) => {
      if (e.origin !== window.location.origin || e.source !== frame.current?.contentWindow) return;
      if (e.data?.m3e === "prompt" && typeof e.data.text === "string") setPrompt(e.data.text);
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  function send() {
    sessionStorage.setItem(DRAFT, prompt);
    router.push("/");
  }

  return (
    <PageFrame
      current="/studio"
      tools={
        <button onClick={send} disabled={!prompt} title={prompt ? "writes the copied prompt in the chat box" : "copy a prompt in the studio first"} className="rounded bg-accent px-3 py-1 font-bold whitespace-nowrap text-bg disabled:opacity-40">
          Send to chat
        </button>
      }
    >
      <iframe ref={frame} src="/m3" title="studio" allow="clipboard-write" className="min-h-0 w-full flex-1 border-0" />
    </PageFrame>
  );
}
