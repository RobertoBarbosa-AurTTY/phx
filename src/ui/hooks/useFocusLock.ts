import { useEffect, useState } from "react";
import { FOCUS, lockReason, readDesk } from "../../lib/focusMode.js";
import { syncNvimLock } from "../../lib/nvim.js";

/** Why focus mode has phx locked right now; always undefined outside `--foco`. */
export function useFocusLock(): string | undefined {
  const [reason, setReason] = useState<string | undefined>(FOCUS ? "verificando a tela…" : undefined);
  useEffect(() => {
    if (!FOCUS) return;
    const own = Number(process.env.WINDOWID);
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const check = async () => {
      const next = lockReason(own, await readDesk(own));
      if (stopped) return;
      setReason(next);
      await syncNvimLock(next);
      if (!stopped) timer = setTimeout(check, 500);
    };
    void check();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, []);
  return reason;
}
