import "@fontsource-variable/jetbrains-mono";
import "./styles.css";
import { useEffect } from "react";
import { createRoot } from "react-dom/client";
import { AgentOpsPage } from "@/components/agentops/agentops";
import { ArchitecturePage } from "@/components/architecture/architecture";
import { CodeGraphPage } from "@/components/codegraph/codegraph";
import { CodeTrustPage } from "@/components/codetrust/codetrust";
import { MemoryPage } from "@/components/memory-page";
import { SecurityPage } from "@/components/security/security";
import { Shell } from "@/components/shell";
import { StudioPage } from "@/components/studio/studio";
import { Pages } from "@/lib/router";

const PAGES = { "/": Shell, "/memory": MemoryPage, "/architecture": ArchitecturePage, "/studio": StudioPage, "/security": SecurityPage, "/codegraph": CodeGraphPage, "/agentops": AgentOpsPage, "/codetrust": CodeTrustPage };

/** A file dropped outside the places that take one must not replace the page. */
function App() {
  useEffect(() => {
    const ignore = (e: DragEvent) => e.preventDefault();
    window.addEventListener("dragover", ignore);
    window.addEventListener("drop", ignore);
    return () => {
      window.removeEventListener("dragover", ignore);
      window.removeEventListener("drop", ignore);
    };
  }, []);
  return <Pages pages={PAGES} />;
}

createRoot(document.getElementById("root")!).render(<App />);
