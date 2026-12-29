/** The architecture the user drew on phx-web's architecture page (web/src/lib/architecture.ts), for every session of that folder. */
import { existsSync } from "node:fs";
import { join } from "node:path";

const FILE = "docs/architecture.generated.md";

export const architecturePrompt = (cwd: string): string =>
  existsSync(join(cwd, FILE))
    ? `The user decided the architecture of this project in ${FILE}. Read it before you plan, write or change code, and follow it. Ask the user about what it marks as "to decide" when your work depends on it, and before going against it. It is made from docs/architecture.json: to change the architecture, follow the user's request there, never in the generated file.`
    : "";
