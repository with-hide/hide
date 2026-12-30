// The phone's keyboard inside the apps. There the web view itself is made shorter and taller with it, so the page takes no height of
// its own (`viewport.ts` does in a browser). But the iPhone draws nothing new of a page for the first tenth of a second and more that its
// keyboard comes up, by when that is most of the way there. So what goes with it is ready before:
//
// - A sheet opened on a field is laid out over the keyboard at once, by the height that last had, and rises there in one motion
//   (`data-phone-keyboard-comes` in mobile.css). The page under it keeps its height.
// - What stands at the foot of a conversation is carried by the app (`carry` in `ShellViewController.swift`), which is told what that is
//   as a finger comes down.

import { standsAt } from "../components/ui/sheet-pull";
import { fromEnd } from "../conversationScroll";
import { LONG_PRESS_MS } from "../lib/useLongPress";
import { layerOpen } from "./appBack";
import { tellRiding, type Riding } from "./appBridge";
import { appHost } from "./appHost";
import { isWriting } from "./viewport";

/** The page's height under a sheet whose field has the keyboard, and the home bar's room at its foot. */
const PAGE_HEIGHT = "--phone-page-height";
const PAGE_INSET = "--phone-page-inset";
/** The height of the keyboard on its way up under such a sheet. */
const KEYBOARD_HEIGHT = "--phone-keyboard-height";
const KEPT = "hide.phone.keyboard-height";
const SHEET = "[data-slot='sheet-content'][data-side='bottom'][data-state='open']";
/** What keeps the keyboard up as it is pressed, or goes elsewhere. */
const PRESSED = "button, a, label, summary, [role='button'], input, textarea, select, [contenteditable]";
/** Less than any keyboard is tall. */
const NO_KEYBOARD = 120;
/** The share of the screen a first keyboard is taken to have, a little under what one takes: a sheet goes on up with a taller one. */
const FIRST_SHARE = 0.34;
/** A keyboard that has not come by then is not coming, as where one of its own is connected to the phone. */
const COMES_WITHIN_MS = 1000;
/** A finger down for this long is about to hold, which opens something of its own. */
const HOLDS_MS = LONG_PRESS_MS - 50;

/** How tall the keyboard last was, on a screen of `whole`; 0 where none came. */
function lastHeight(whole: number): number {
  let kept: string | null = null;
  try { kept = localStorage.getItem(KEPT); } catch { /* the first one's is as good */ }
  return kept === null ? Math.round(whole * FIRST_SHARE) : Number(kept) || 0;
}
function keepHeight(height: number): void {
  try { localStorage.setItem(KEPT, String(height)); } catch { /* the next sheet takes it for a first one */ }
}

/** Follows the keyboard in the apps until the returned stop; nothing in a browser. */
export function followAppKeyboard(view: Pick<Window, "innerHeight" | "addEventListener" | "removeEventListener"> = window, root: HTMLElement = document.documentElement): () => void {
  if (!appHost()) return () => {};
  const page = root.ownerDocument;
  /** The web view's height with no keyboard. */
  let whole = view.innerHeight;
  /** The page's height under a sheet's field; null while the page makes room for the keyboard itself. */
  let kept: number | null = null;
  let waits: ReturnType<typeof setTimeout> | undefined;
  const came = () => {
    clearTimeout(waits);
    delete root.dataset.phoneKeyboardComes;
    root.style.removeProperty(KEYBOARD_HEIGHT);
  };
  const letGo = () => {
    kept = null;
    came();
    root.style.removeProperty(PAGE_HEIGHT);
    root.style.removeProperty(PAGE_INSET);
  };
  const enter = () => {
    const field = page.activeElement;
    if (!isWriting(field)) return;
    const sheet = field.closest(SHEET);
    if (!sheet) return letGo();
    if (kept !== null) return;
    kept = view.innerHeight;
    root.style.setProperty(PAGE_INSET, getComputedStyle(page.getElementById("root")!).getPropertyValue("--phone-inset-bottom"));
    root.style.setProperty(PAGE_HEIGHT, `${kept}px`);
    // A sheet that stands already goes up with the keyboard.
    const height = lastHeight(whole);
    if (height === 0 || view.innerHeight < whole || standsAt(sheet) === 0) return;
    root.style.setProperty(KEYBOARD_HEIGHT, `${height}px`);
    root.dataset.phoneKeyboardComes = "";
    waits = setTimeout(() => { keepHeight(0); came(); }, COMES_WITHIN_MS);
  };
  // As its field is left the keyboard still stands as tall as it was; one left before that came says nothing.
  const leave = (event: FocusEvent) => {
    const height = whole - view.innerHeight;
    if (isWriting(event.target) && height > NO_KEYBOARD) keepHeight(height);
  };
  const resize = () => {
    whole = Math.max(whole, view.innerHeight);
    if (kept === null) return;
    if (view.innerHeight >= kept) letGo();
    else if (view.innerHeight <= kept - lastHeight(whole)) came();
  };
  // Told in the page's next frame, once what the finger itself changes is laid out: well before its press opens or closes the keyboard.
  // A finger that scrolls or holds presses nothing, and what a hold opens is not what rode.
  let rests: ReturnType<typeof setTimeout> | undefined;
  const nothing = () => { clearTimeout(rests); tellRiding(null); };
  const press = ({ target }: PointerEvent) => {
    clearTimeout(rests);
    rests = setTimeout(nothing, HOLDS_MS);
    requestAnimationFrame(() => tellRiding(riding(page, target, view.innerHeight < whole)));
  };
  const lift = () => clearTimeout(rests);
  page.addEventListener("focusin", enter);
  page.addEventListener("focusout", leave);
  page.addEventListener("pointerdown", press, { capture: true, passive: true });
  page.addEventListener("pointerup", lift, { capture: true, passive: true });
  page.addEventListener("pointercancel", nothing, { capture: true, passive: true });
  view.addEventListener("resize", resize);
  return () => {
    lift();
    page.removeEventListener("focusin", enter);
    page.removeEventListener("focusout", leave);
    page.removeEventListener("pointerdown", press, { capture: true });
    page.removeEventListener("pointerup", lift, { capture: true });
    page.removeEventListener("pointercancel", nothing, { capture: true });
    view.removeEventListener("resize", resize);
    letGo();
  };
}

/**
 * What a keyboard that came or went after a press on `pressed` would take with it: the open sheet, or the foot of the conversation on
 * view, with the words over it while they stand at their end. Nothing where the press itself may turn the page to something else.
 */
function riding(page: Document, pressed: EventTarget | null, up: boolean): Riding | null {
  const sheet = [...page.querySelectorAll(SHEET)].at(-1);
  if (sheet) return up || !isWriting(pressed) ? "sheet" : { under: 0, from: sheet.getBoundingClientRect().top };
  if (layerOpen() || (up && pressed instanceof Element && pressed.closest(PRESSED))) return null;
  const column = page.querySelector("[data-phone-page='top'] [data-phone-box]")?.parentElement;
  const foot = column?.querySelector("[data-phone-over-box]:not(:empty), [data-phone-box]");
  if (!column || !foot) return null;
  const talk = column.querySelector<HTMLElement>("[data-phone-talk]");
  const words = talk?.querySelector<HTMLElement>("[data-desk-thread-conversation]") ?? talk;
  const under = talk?.getBoundingClientRect().top ?? 0;
  return { under, from: words && words.scrollHeight > words.clientHeight && fromEnd(words) < 1 ? under : foot.getBoundingClientRect().top };
}
