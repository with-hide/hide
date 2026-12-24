// The phone app's entry (PRD mobile-companion D-02, D-16, B38): follow the
// phone's light or dark choice (settings.ts) and the operator's color theme
// (hide-color-theme D-12), register the service worker that caches the static
// shell and shows pushes, and start the one socket.

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../index.css";
import "./mobile.css";
import { App } from "./App";
import { currentHost, openAddress, openNoticed, start } from "./connection";
import { PhoneLanguageBoundary } from "./language";
import { openKey } from "./protocol";
import { SHEET_PULLED } from "../components/ui/sheet-pull";
import { tapFelt } from "./appBridge";
import { markAppHost, serviceWorkerAllowed } from "./appHost";
import { followAppSpeech } from "./appSpeech";
import { scrollToTop } from "./keptTop";
import { followNativeLinks } from "./nativeLink";
import { followPushOpens, pushOpenAddress } from "./pushOpen";
import { followPhoneTheme } from "./settings";
import { followVisualViewport } from "./viewport";
import { patch, usePhone } from "./store";
import { PALETTE_HIDE_CLASS, readColorTheme } from "../theme";

markAppHost();
// Dictation and talk mode in a bot's box hear and speak with the app's own recognizer and voice (`HideSpeech`).
followAppSpeech();
followPhoneTheme();
followVisualViewport();
document.addEventListener(SHEET_PULLED, tapFelt);
// The iPhone's status bar was tapped, which the app hands over (`HideAppPlugin.swift`): the page itself scrolls nothing for it.
window.addEventListener("statusTap", scrollToTop);
// A pairing link that opens the app while a computer is connected goes to the start page, which asks before connecting.
followNativeLinks((_pair, link) => window.location.assign(`/${new URL(link).hash}`), () => patch({ relayError: "qrError" }));

// A tapped notification of the app names a computer and an agent: this computer opens it here, another as `openAddress` does.
followPushOpens((target) => {
  const key = openKey(target.tag);
  if (key && (currentHost()?.room ?? new URLSearchParams(location.search).get("host")) === target.room) openNoticed(key);
  else openAddress(pushOpenAddress(target));
});

const followColorTheme = (value: string | null) =>
  document.documentElement.classList.toggle(PALETTE_HIDE_CLASS, readColorTheme(value).choice === "hide");
followColorTheme(usePhone.getState().colorTheme);
usePhone.subscribe((state, previous) => {
  if (state.colorTheme !== previous.colorTheme) followColorTheme(state.colorTheme);
});

if (serviceWorkerAllowed()) {
  void navigator.serviceWorker.register("/sw.js", { scope: "/" }).catch(() => patch({ relayError: "loadError" }));
  // A tapped notification while the app is open: the worker names the agent (B32).
  navigator.serviceWorker.addEventListener("message", (event: MessageEvent<{ type?: string; tag?: string }>) => {
    const key = event.data?.type === "open" && event.data.tag ? openKey(event.data.tag) : null;
    if (key) openNoticed(key);
  });
}

// The saved computers and the last list are read before anything is drawn: until then there is no unpaired state to show.
patch({ screen: "starting" });
start();

const container = document.getElementById("root");
if (!container) throw new Error("root missing");
createRoot(container).render(
  <StrictMode>
    <PhoneLanguageBoundary />
    <App />
  </StrictMode>,
);
