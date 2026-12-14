// Screen control for an app step that needs the real mouse and keyboard
// (mission-156 takeover): the request and its answer (`takeover.ts`), the
// step itself (`step.ts`) and the headed agent-desktop it drives (`headed.ts`).

import type { TFunction } from "i18next";
import { shownAppName } from "../../../../../web/src/hostAsk";
import type { ScreenAction } from "./step";

export { Takeover, MAX_ASKING, SCREEN_PATH, type TakeoverDeps } from "./takeover";
export { runScreenStep, type HeadedTool, type ScreenAction, type StepOutcome } from "./step";
export { HeadedAgentDesktop } from "./headed";

/** What the step will do, in the operator's language: the mini's second line and the thread's question after its title. */
export function screenLine(action: ScreenAction, t: TFunction<"translation">): string {
  const app = shownAppName(action.app) || action.windowTitle;
  const label = (action.label || action.windowTitle).slice(0, 60);
  switch (action.kind) {
    case "click":
      return t("native.ask.screen.click", { app, label });
    case "fill":
    case "type":
      return t("native.ask.screen.type", { app, label });
    case "scroll":
      return t("native.ask.screen.scroll", { app, label });
    case "press":
      return t("native.ask.screen.press", { app, key: action.key });
  }
}

/** The system's select-all chord, which a `fill` presses before it types. */
export const selectAllChord = (platform: NodeJS.Platform): string => (platform === "darwin" ? "cmd+a" : "ctrl+a");
