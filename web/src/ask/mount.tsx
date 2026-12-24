// Mounts the small window's page (`?ask=1`, Ask with a hotkey): the host
// opened it with its language and OS in the address (`desktop/src/main/ask/
// askWindow.ts`) and hands it the pick through `window.hideAsk`, which only
// its preload exposes; the page never reaches the host otherwise.

import { StrictMode } from "react";
import type { Root } from "react-dom/client";
import { clientI18n } from "../i18n/translator";
import { isInterfaceLanguage } from "../i18n/locale";
import { TooltipProvider } from "../components/ui/tooltip";
import { AskApp } from "./AskApp";
import { seeThrough } from "./page";

export function mountAsk(root: Root, params: URLSearchParams) {
  const language = params.get("lang");
  if (isInterfaceLanguage(language)) {
    void clientI18n.changeLanguage(language);
    document.documentElement.lang = language;
  }
  seeThrough();
  root.render(
    <StrictMode>
      <TooltipProvider>
        <AskApp bridge={window.hideAsk ?? null} platform={params.get("platform") ?? "darwin"} />
      </TooltipProvider>
    </StrictMode>,
  );
}
