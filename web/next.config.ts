import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  // Next's badge sat on top of the AGENT button; build errors still show.
  devIndicators: false,
  // The stack banner is a free gift to an attacker; drop it.
  poweredByHeader: false,
  // Hardening on every response: no MIME sniffing, and framing only by our own pages (the studio iframe
  // is same-origin). frame-ancestors covers clickjacking without a script-src CSP that could break Next.
  headers: async () => [
    {
      source: "/:path*",
      headers: [
        { key: "X-Content-Type-Options", value: "nosniff" },
        { key: "X-Frame-Options", value: "SAMEORIGIN" },
        { key: "Content-Security-Policy", value: "frame-ancestors 'self'" },
      ],
    },
  ],
  // The studio tab's editor (studio/, built into public/m3): its pages are folders with an index.html.
  rewrites: async () => [
    { source: "/m3", destination: "/m3/index.html" },
    { source: "/m3/:page(projects|mcp)", destination: "/m3/:page/index.html" },
  ],
  // The library is a view of the learning page: old addresses still open it (their query goes along).
  redirects: async () => [
    { source: "/library", destination: "/learning?library=1", permanent: false },
    { source: "/product", destination: "/architecture", permanent: false },
  ],
  cacheComponents: true,
  partialPrefetching: true,
  turbopack: {
    // phx has its own bun.lock one folder up; without this Next may take that folder as the root.
    root: __dirname,
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
};

export default nextConfig;
