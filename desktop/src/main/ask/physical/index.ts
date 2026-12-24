// What Hide asks the person before an app step: the real mouse for a click or
// a wheel scroll, or a step that is hard to undo. The request and its answer
// (`takeover.ts`), the mouse's step (`step.ts`), the headed agent-desktop it
// drives (`headed.ts`), and what is kept of a confirmed step (`journal.ts`).

import type { TFunction } from "i18next";
import { shownAppName } from "../../../../../web/src/hostAsk";
import type { ActConfirm, ActTakeover, ConfirmWords } from "../act/contract";
import { saysAmount } from "../act/finalWords";
import type { ScreenAction } from "./step";

export { Takeover, MAX_ASKING, SCREEN_PATH, type TakeoverDeps } from "./takeover";
export { runScreenStep, type HeadedTool, type ScreenAction, type StepOutcome } from "./step";
export { HeadedAgentDesktop } from "./headed";
export { FinalJournal } from "./journal";

/** What the step will do, in the operator's language: the mini's second line and the thread's question after its title. */
export function screenLine(action: ScreenAction, t: TFunction<"translation">): string {
  const app = shownAppName(action.app) || action.windowTitle;
  const label = (action.label || action.windowTitle).slice(0, 60);
  if (action.kind === "scroll") return t("native.ask.screen.scroll", { app, label });
  // A press that went with nothing seen of it: the operator looks first, and allows only if it did not happen.
  return t(action.mayHaveRun ? "native.ask.screen.clickAgain" : "native.ask.screen.click", { app, label });
}

/** The most one card carries, in characters; what is past it is said, never left out unsaid. */
const FINAL_TEXT_MAX = 16_000;

/** A key as its keyboard names it. */
const keyName = (key: string): string =>
  key.split("+").map((part) => (part.toLowerCase() === "return" || part.toLowerCase() === "enter" ? (process.platform === "darwin" ? "Return" : "Enter") : `${part.charAt(0).toUpperCase()}${part.slice(1)}`)).join("+");

/** The app and the room or document as its window names it. */
function placeOf(confirm: ActConfirm, t: TFunction<"translation">): string {
  const app = (shownAppName(confirm.app) || confirm.windowTitle).slice(0, 40);
  const title = confirm.windowTitle.replace(/\s+/g, " ").trim().slice(0, 80);
  return title === "" || title === app ? app : t("native.ask.final.place", { app, title });
}

/**
 * A hard-to-undo step on its card, in the operator's language: one sentence
 * of what will happen and where, everything that goes with it as it stands
 * in the boxes, the word of the button that does it, and, where not all of
 * it could be read, that it could not.
 */
export function confirmWords(confirm: ActConfirm, t: TFunction<"translation">, language: ActTakeover["language"]): Pick<ActTakeover, "line" | "language"> & ConfirmWords {
  const { kind, texts } = confirm;
  const values = { place: placeOf(confirm, t), label: confirm.label };
  const said = (text: string | null): string => text ?? t("native.ask.final.secret");
  const written = texts.length === 1 && texts[0]!.text !== null && kind === "send" ? texts[0]!.text : texts.map(({ name, text }) => (name ? `${name}: ${said(text)}` : said(text))).join("\n");
  // A payment's button may be the one place that says how much.
  const amount = kind === "pay" && saysAmount(confirm.label);
  const line =
    kind === "send" ? t(texts.length > 0 ? "native.ask.final.send" : "native.ask.final.sendBare", values)
    : kind === "submit" ? t(values.label ? "native.ask.final.submitBy" : "native.ask.final.submit", values)
    : kind === "delete" ? t("native.ask.final.delete", values)
    : kind === "pay" ? t(amount ? "native.ask.final.payBy" : "native.ask.final.pay", values)
    : t("native.ask.final.step", values);
  const all = [confirm.near && t("native.ask.final.near", { words: confirm.near }), confirm.about, written].filter((part) => part.trim() !== "").join("\n");
  const note = confirm.missing ? t("native.ask.final.unread") : confirm.whole && all.length <= FINAL_TEXT_MAX ? "" : t("native.ask.final.partial");
  const act = t(`native.ask.final.yes.${kind}`);
  return { line, language, text: all.slice(0, FINAL_TEXT_MAX), note, yes: confirm.press.kind === "click" ? act : t("native.ask.final.byKey", { act, key: keyName(confirm.press.key) }) };
}
