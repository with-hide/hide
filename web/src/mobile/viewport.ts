// The phone app's screen height follows what the keyboard leaves of it. The iOS app's web view shrinks by itself when the
// keyboard shows; a browser or a Home Screen app keeps its page as tall and shrinks only the visual viewport, so the page
// takes that height here (`--phone-viewport-height`, read by mobile.css) and a detail's reply bar and last line stay above
// the keyboard on both. The Android app's web view is made shorter by its app as well, and Chromium takes the keyboard off its visual
// viewport once more until the two agree, which drew the box under the head for a frame, so there the page is as tall as its window.
//
// The visual viewport also changes while a list scrolls: Safari and Chrome fold their toolbar away as the page moves and
// bring it back as it returns. That scroll is the reader's, and only the keyboard's own move of the page is taken back.
//
// While a field being written in has the keyboard, the page stays at its top whenever the browser moves it: the page is as
// tall as what shows, so any move is the browser bringing the field up, and it lands before, with or after the resize (Safari
// often pans the visual viewport a few hundred milliseconds after it), so every move is answered, not only the resize.
//
// While it does, what stands over a conversation's box folds to a line, so the conversation keeps the room (`useOverBoxFold`).

import { useMemo, useSyncExternalStore } from "react";
import type { BoxFold } from "../components/desk/thread-asks";
import { appPlatform } from "./appHost";

export const VIEWPORT_HEIGHT = "--phone-viewport-height";

// The fields a phone writes in with its keyboard; a check box, a button or a range raises none.
const WRITING = "textarea, [contenteditable]:not([contenteditable='false']), input:not([type]), input[type='text'], input[type='search'], input[type='email'], input[type='url'], input[type='tel'], input[type='password'], input[type='number']";

/** Whether the keyboard is up for a field of this page: one it writes in has the focus. */
function writing(page: Document): boolean {
  return page.activeElement instanceof Element && page.activeElement.matches(WRITING);
}

/** The part of the screen a keyboard takes at least; a browser's own bars take less as they fold away and come back. */
const KEYBOARD_SHARE = 0.2;

// Whether a field is being written in under the phone's keyboard, and whether the person pressed what gave its room up open meanwhile.
let keyboard = { up: false, opened: false };
const told = new Set<() => void>();
function setKeyboard(next: typeof keyboard): void {
  if (next.up === keyboard.up && next.opened === keyboard.opened) return;
  keyboard = next;
  for (const tell of told) tell();
}
const onKeyboard = (tell: () => void) => {
  told.add(tell);
  return () => { told.delete(tell); };
};
const folds = () => keyboard.up && !keyboard.opened;
const unfold = () => setKeyboard({ ...keyboard, opened: true });

/** Folds what stands over the box again, as the person goes back to the words: a press on the field, or on a question's `답하기`. */
export const foldOverBox = () => setKeyboard({ ...keyboard, opened: false });

/** Whether what stands over the box gives its room to the conversation, a line of it left, and the press that opens it again until the keyboard goes. */
export function useOverBoxFold(): BoxFold {
  const folded = useSyncExternalStore(onKeyboard, folds);
  return useMemo(() => ({ folded, onUnfold: unfold }), [folded]);
}

/** Whether the field that has the keyboard is a conversation's box (`BoxFoot`); the find's, over the conversation, moves nothing under it. */
const inBox = (field: EventTarget | null): boolean => field instanceof Element && field.matches(WRITING) && field.closest("[data-phone-box]") !== null;

type View = Pick<Window, "visualViewport" | "innerHeight" | "scrollTo" | "addEventListener" | "removeEventListener">;

/** Follows the height the keyboard leaves until the returned stop is called; nothing where the browser has none. */
export function followVisualViewport(view: View = window, root: HTMLElement = document.documentElement): () => void {
  const viewport = view.visualViewport;
  if (!viewport) return () => {};
  const inAndroid = appPlatform() === "android";
  const resizes: Pick<EventTarget, "addEventListener" | "removeEventListener"> = inAndroid ? view : viewport;
  const height = () => (inAndroid ? view.innerHeight : viewport.height);
  // With no field being written in, the page's scroll is the reader's and stays.
  const holdTop = () => {
    if (writing(root.ownerDocument)) view.scrollTo(0, 0);
  };
  // The screen with no keyboard over it, and whether the keyboard took its part of it since the box was entered. The box is under the
  // keyboard from the moment it is entered, so what gives it room moves with it; Android's back key takes the keyboard away and leaves
  // the field entered, so once it has come only the height says that it went.
  const rest = { width: viewport.width, height: height() };
  let came = false;
  const covered = () => height() < rest.height * (1 - KEYBOARD_SHARE);
  const measure = () => {
    if (!writing(root.ownerDocument)) {
      rest.width = viewport.width;
      rest.height = height();
    }
    if (!inBox(root.ownerDocument.activeElement)) {
      came = false;
      return setKeyboard({ up: false, opened: false });
    }
    // Turned on its side meanwhile, the screen's own height is not known until the field is left.
    if (viewport.width !== rest.width) rest.height = Infinity;
    if (covered()) {
      came = true;
      if (!keyboard.up) setKeyboard({ up: true, opened: false });
    } else if (came) {
      came = false;
      setKeyboard({ up: false, opened: false });
    }
  };
  const enter = () => {
    if (!inBox(root.ownerDocument.activeElement)) return;
    came = covered();
    if (!keyboard.up) setKeyboard({ up: true, opened: false });
  };
  const leave = (event: FocusEvent) => {
    // On to another field of the box, the keyboard stays.
    if (inBox(event.relatedTarget)) return;
    came = false;
    setKeyboard({ up: false, opened: false });
  };
  const follow = () => {
    root.style.setProperty(VIEWPORT_HEIGHT, `${height()}px`);
    holdTop();
    measure();
  };
  follow();
  root.ownerDocument.addEventListener("focusin", enter);
  root.ownerDocument.addEventListener("focusout", leave);
  resizes.addEventListener("resize", follow);
  // Safari pans the visual viewport without scrolling the page, and Chrome scrolls the page: each says so on its own target.
  viewport.addEventListener("scroll", holdTop);
  view.addEventListener("scroll", holdTop);
  return () => {
    root.ownerDocument.removeEventListener("focusin", enter);
    root.ownerDocument.removeEventListener("focusout", leave);
    setKeyboard({ up: false, opened: false });
    resizes.removeEventListener("resize", follow);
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
