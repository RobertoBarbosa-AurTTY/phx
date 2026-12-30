import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

/** The checker the agents run (tools/architecture.ts), in one file without dependencies. */
export default defineConfig({
  publicDir: false,
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  build: { ssr: "tools/architecture.ts", outDir: "dist-tools", target: "node20", minify: false, rollupOptions: { output: { entryFileNames: "architecture.cjs", format: "cjs" } } },
  ssr: { noExternal: true },
});
