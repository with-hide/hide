import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { hostPlatform } from "./host";
import { ASK_PARAM } from "./hostAsk";
import { MINI_PARAM } from "./ask/hostMini";
import { systemName } from "./settings/agentRows";
import "./index.css";

// What the styles draw by the system the page runs on, which CSS cannot ask: Windows' own monospace fonts (`index.css`).
document.documentElement.dataset.system = (systemName(hostPlatform()) ?? "").toLowerCase();

const container = document.getElementById("root");
if (!container) throw new Error("root missing");
const root = createRoot(container);

const params = new URLSearchParams(window.location.search);

// The System gallery exists only in a dev build: `import.meta.env.DEV` is
// false in `vite build`, so the import is dropped and hided never serves it.
if (import.meta.env.DEV && window.location.pathname === "/gallery") {
  void import("./gallery/mount").then(({ mountGallery }) => mountGallery(root));
} else if (params.get(ASK_PARAM) === "1") {
  // The small window of Ask with a hotkey loads its page only here (`web/src/ask/`).
  void import("./ask/mount").then(({ mountAsk }) => mountAsk(root, params));
} else if (params.get(MINI_PARAM) === "1") {
  // The screen mini (mission-156 takeover) loads its page only here.
  void import("./ask/mountMini").then(({ mountMini }) => mountMini(root, params));
} else if (params.has("practice")) {
  // The practice window loads its chapters only here, so the shell's own page carries none of them.
  void import("./practice/mount").then(({ mountPractice }) => mountPractice(root, params));
} else {
  root.render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
