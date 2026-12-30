import { useSearchParams } from "@/lib/router";
import { M3 } from "./m3";
import { ProjectDesign } from "./project-design";

/** ?app: the screens of the project in use, instead of the studio's own projects. */
export function StudioPage() {
  return useSearchParams().has("app") ? <ProjectDesign /> : <M3 />;
}
