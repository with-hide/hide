// The phone app's screen height follows what the keyboard leaves of it. A browser or a Home Screen app keeps its page as tall and
// shrinks only the visual viewport, so the page takes that height here (`--phone-viewport-height`, read by mobile.css) and a detail's
// reply bar and last line stay above the keyboard. The apps make their web view itself shorter, so there the page is as tall as that
// and nothing is set: a height told a frame late moved a sheet twice (`appKeyboard.ts` has what the apps need besides).
//
// The visual viewport also changes while a list scrolls: Safari and Chrome fold their toolbar away as the page moves and
// bring it back as it returns. That scroll is the reader's, and only the keyboard's own move of the page is taken back.
//
// While a field being written in has the keyboard, the page stays at its top whenever the browser moves it: the page is as
// tall as what shows, so any move is the browser bringing the field up, and it lands before, with or after the resize (Safari
// often pans the visual viewport a few hundred milliseconds after it), so every move is answered, not only the resize.
//
// What stands over a conversation's box stands folded to a line on the phone, so the conversation keeps the room, and opens at a press
// (`useOverBoxFold`); entering the box folds it again.

import { useMemo, useSyncExternalStore } from "react";
import type { BoxFold } from "../components/desk/thread-asks";
import { appHost } from "./appHost";
import { placeKey } from "./stack";
import { placeOnView, usePhone } from "./store";

export const VIEWPORT_HEIGHT = "--phone-viewport-height";

// The fields a phone writes in with its keyboard; a check box, a button or a range raises none.
const WRITING = "textarea, [contenteditable]:not([contenteditable='false']), input:not([type]), input[type='text'], input[type='search'], input[type='email'], input[type='url'], input[type='tel'], input[type='password'], input[type='number']";

/** Whether `field` is one the keyboard is up for while it has the focus. */
export const isWriting = (field: EventTarget | null): field is HTMLElement => field instanceof HTMLElement && field.matches(WRITING);

// The screen whose over-box lines the person pressed open; null while every screen's stand folded.
let openedOn: string | null = null;
const told = new Set<() => void>();
function setOpened(next: string | null): void {
  if (next === openedOn) return;
  openedOn = next;
  for (const tell of told) tell();
}
const onOpened = (tell: () => void) => {
  told.add(tell);
  return () => { told.delete(tell); };
};
const openedNow = () => openedOn;

/** Folds what stands over the box again, as the person goes back to the words: the box entered, a press on its field, or a question's `답하기`. */
export const foldOverBox = () => setOpened(null);

/**
 * Whether what stands over the box gives its room to the conversation, a line of it left, and the press that opens it: on this screen
 * alone, which keeps it open, as a screen gone back to stands as it was, until the person goes back to the words.
 */
export function useOverBoxFold(): BoxFold {
  const screen = usePhone((s) => placeKey(placeOnView(s)));
  const open = useSyncExternalStore(onOpened, openedNow) === screen;
  return useMemo(() => ({ folded: !open, onUnfold: () => setOpened(screen) }), [open, screen]);
}

/** Whether the field that has the keyboard is a conversation's box (`BoxFoot`); the find's, over the conversation, moves nothing under it. */
const inBox = (field: EventTarget | null): boolean => isWriting(field) && field.closest("[data-phone-box]") !== null;

type View = Pick<Window, "visualViewport" | "innerHeight" | "scrollTo" | "addEventListener" | "removeEventListener">;

/** Follows the height the keyboard leaves until the returned stop is called; nothing where the browser has none. */
export function followVisualViewport(view: View = window, root: HTMLElement = document.documentElement): () => void {
  const viewport = view.visualViewport;
  if (!viewport) return () => {};
  const inApp = appHost();
  // With no field being written in, the page's scroll is the reader's and stays.
  const holdTop = () => {
    if (isWriting(root.ownerDocument.activeElement)) view.scrollTo(0, 0);
  };
  // Entering the box is the person going back to the words, by a press or by a question's `답하기`.
  const enter = () => {
    if (inBox(root.ownerDocument.activeElement)) foldOverBox();
  };
  const follow = () => {
    if (!inApp) root.style.setProperty(VIEWPORT_HEIGHT, `${viewport.height}px`);
    holdTop();
  };
  follow();
  root.ownerDocument.addEventListener("focusin", enter);
  viewport.addEventListener("resize", follow);
  // Safari pans the visual viewport without scrolling the page, and Chrome scrolls the page: each says so on its own target.
  viewport.addEventListener("scroll", holdTop);
  view.addEventListener("scroll", holdTop);
  return () => {
    root.ownerDocument.removeEventListener("focusin", enter);
    foldOverBox();
    viewport.removeEventListener("resize", follow);
    viewport.removeEventListener("scroll", holdTop);
    view.removeEventListener("scroll", holdTop);
    root.style.removeProperty(VIEWPORT_HEIGHT);
  };
}

/**
 * Keeps `field`, written in within a page that scrolls under a bar (`bar`), where the person opened it, moved only as far as it takes
 * to stand whole between the bar and the keyboard, so what it answers stays in sight over it. An Android's browser brings the field of
 * a page the keyboard made shorter up to the page's top by itself, under the bar and with the question out of sight, before or after
 * the resize, so every move is answered until a finger comes down on the page, which is the person's to scroll then; a press on the field,
 * which brings a closed keyboard back without focusing it anew, holds it again from there. The returned stop ends it.
 */
export function holdField(field: HTMLElement, scroller: Element, bar: Element, view: Pick<Window, "visualViewport"> = window): () => void {
  /** Where the page stood as the field was opened; null while the page is the person's. */
  let opened: number | null = null;
  const hold = () => {
    if (opened === null) return;
    const { top, bottom } = field.getBoundingClientRect();
    const room = parseFloat(getComputedStyle(field).getPropertyValue("--spacing-lg")) || 0;
    const now = scroller.scrollTop;
    const lowest = now + bottom + room - scroller.getBoundingClientRect().bottom;
    const highest = now + top - room - bar.getBoundingClientRect().bottom;
    const to = Math.round(Math.min(Math.max(opened, lowest), highest));
    if (Math.abs(to - now) > 1) scroller.scrollTop = to;
  };
  const begin = () => {
    opened = scroller.scrollTop;
    hold();
  };
  const letGo = () => { opened = null; };
  begin();
  field.addEventListener("click", begin);
  scroller.addEventListener("touchstart", letGo, { passive: true });
  scroller.addEventListener("scroll", hold, { passive: true });
  view.visualViewport?.addEventListener("resize", hold);
  return () => {
    field.removeEventListener("click", begin);
    scroller.removeEventListener("touchstart", letGo);
    scroller.removeEventListener("scroll", hold);
    view.visualViewport?.removeEventListener("resize", hold);
  };
}
