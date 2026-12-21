import { readFileSync } from "node:fs";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { DIRECT_PORT, PHONE_PROTOCOL } from "./src/mobile/phoneVersion";

// Public build contract: the only relay override, loopback allowed for isolated tests.
const relay = new URL(process.env.VITE_HIDE_RELAY_URL || "wss://relay.withhide.dev/ws");
if (relay.username || relay.password || relay.search || relay.hash ||
    (relay.protocol !== "wss:" && !(relay.protocol === "ws:" && ["127.0.0.1", "localhost", "[::1]"].includes(relay.hostname)))) {
  throw new Error("VITE_HIDE_RELAY_URL must be a credential-free WSS URL or loopback WS URL");
}
const csp = `default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self' ${relay.origin} wss://*.ts.net:${DIRECT_PORT}; worker-src 'self'; manifest-src 'self'; media-src 'self' blob:; frame-src 'self'; base-uri 'none'; form-action 'none'; object-src 'none'`;

export default defineConfig(({ mode }) => {
  const root = mode === "loader";
  return {
    plugins: [react(), tailwindcss(), {
      name: "phone-security",
      transformIndexHtml(html) {
        return html.replace("<head>", `<head><meta http-equiv="Content-Security-Policy" content="${csp}">`);
      },
      // The frame an HTML file is drawn in sits beside the bundle's page, which loads it by the relative address
      // `look-frame.html`. It keeps its own content policy.
      generateBundle() {
        if (root) return;
        this.emitFile({ type: "asset", fileName: "look-frame.html", source: readFileSync(new URL("./public/m/look-frame.html", import.meta.url)) });
      },
    }],
    publicDir: false,
    // pdf.js's own build for browsers a version or two behind: a phone's web view is its system's, which the desktop app's is not.
    resolve: {
      alias: [
        { find: /^pdfjs-dist$/, replacement: "pdfjs-dist/legacy/build/pdf.mjs" },
        { find: /^pdfjs-dist\/build\//, replacement: "pdfjs-dist/legacy/build/" },
      ],
    },
    base: root ? "/" : `/p/${PHONE_PROTOCOL}/`,
    build: {
      outDir: root ? "phone-dist" : `phone-dist/p/${PHONE_PROTOCOL}`,
      emptyOutDir: true,
      rollupOptions: {
        input: root ? "phone.html" : "phone-bundle.html",
        // The PDF reader's worker is a `.mjs` file, which the iOS app's host serves as no script, so a module worker of it is refused.
        output: { assetFileNames: (asset) => (asset.names.some((name) => name.endsWith(".mjs")) ? "assets/[name]-[hash].js" : "assets/[name]-[hash][extname]") },
      },
    },
  };
});
