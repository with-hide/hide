// Mounts the screen mini's page (`?mini=1`, mission-156 takeover): the host
// opened it with its language and OS in the address (`desktop/src/main/ask/
// mini/miniWindow.ts`) and hands it what to show through `window.hideMini`,
// which only its preload exposes. The window is see-through around the line.

import { StrictMode } from "react";
import type { Root } from "react-dom/client";
import { clientI18n } from "../i18n/translator";
import { isInterfaceLanguage } from "../i18n/locale";
import { TooltipProvider } from "../components/ui/tooltip";
import { MiniApp } from "./MiniApp";
import { seeThrough } from "./page";

export function mountMini(root: Root, params: URLSearchParams) {
  const language = params.get("lang");
  if (isInterfaceLanguage(language)) {
    void clientI18n.changeLanguage(language);
    document.documentElement.lang = language;
  }
  seeThrough();
  root.render(
    <StrictMode>
      <TooltipProvider>
        <MiniApp bridge={window.hideMini ?? null} platform={params.get("platform") ?? "darwin"} />
      </TooltipProvider>
    </StrictMode>,
  );
}
