// How a System layer (menu, dialog, popover, select) joins the shell's one
// Escape owner. `keyboard.ts` answers Escape in the window's capture phase,
// before Radix's own document listener and before xterm could send the byte,
// and closes the innermost registered layer first; so every open layer
// registers its close here, and nested layers close innermost-first.

import { useDismissableLayerSurface } from "@radix-ui/react-dismissable-layer";
import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { ESCAPE_PLACE } from "../../escapeStops";
import { restoreFocus } from "../../terminals";
import { useUiStore } from "../../ui";
import { returnKeyboardFocus } from "../../viewFocus";

/**
 * While `open`, Escape runs `close` before any layer opened earlier. An
 * `inline` layer (a filter or a field inside what is drawn) is passed by the
 * close chords, which close only what covers the screen.
 */
export function useEscapeLayer(open: boolean, close: () => void, base = false, inline = false) {
  const latest = useRef(close);
  useEffect(() => {
    latest.current = close;
  });
  useEffect(() => {
    if (!open) return;
    return useUiStore.getState().pushEscape(() => latest.current(), base, inline);
  }, [open, base, inline]);
}

/**
 * While `stop` is given, it is what Escape does on Hide Bot's screen once no
 * layer, confirmation or overlay is open, with the keyboard in the place `box`
 * stands in, or in no place while it is the one ■ running (`escapeStopFor`,
 * answered by `keyboard.ts`): ■'s own press, never a close (operator decision
 * 2026-12-04). The place is the room's area around the box that carries
 * `ESCAPE_PLACE`, else the box itself.
 */
export function useEscapeStop(stop: (() => void) | undefined, box: RefObject<HTMLElement | null>) {
  const latest = useRef(stop);
  useEffect(() => {
    latest.current = stop;
  });
  const stands = stop !== undefined;
  useEffect(() => {
    if (!stands) return;
    return useUiStore.getState().holdEscapeStop({ stop: () => latest.current?.(), place: () => box.current?.closest(`[${ESCAPE_PLACE}]`) ?? box.current });
  }, [stands, box]);
}

/**
 * Marks a surface whose own press handler stops `mousedown`, such as the
 * terminal, which keeps xterm from starting a selection, as still outside every
 * open layer. A popover or dialog waits for the click before it closes and
 * reads a press whose `mousedown` never reached the document as one something
 * else took, so without this a popover over a terminal stays open when the
 * terminal is pressed. Returns the ref to put on the surface's element.
 */
export function useOutsidePressSurface(): ReturnType<typeof useDismissableLayerSurface> {
  return useDismissableLayerSurface();
}

/**
 * A Radix root's open state, controlled or not, that also registers the
 * Escape layer while `escape` holds. A controlled caller keeps its own state;
 * an uncontrolled one gets it here.
 */
export function useLayerOpen(open: boolean | undefined, defaultOpen: boolean | undefined, onOpenChange: ((open: boolean) => void) | undefined, base = false, escape = true) {
  const [own, setOwn] = useState(defaultOpen ?? false);
  const current = open ?? own;
  const change = useCallback(
    (next: boolean) => {
      if (open === undefined) setOwn(next);
      onOpenChange?.(next);
    },
    [open, onOpenChange],
  );
  useEscapeLayer(current && escape, () => change(false), base);
  return [current, change] as const;
}

/**
 * A modal root's open state, handed to its content. The content part is drawn
 * inside its root while the root is closed too (each automation row keeps its
 * closed remove confirmation), so the content is a layer only while this
 * holds, never merely by being mounted: a row mounting while another dialog
 * closes would otherwise count as a newer layer and keep that dialog's
 * keyboard from coming back.
 */
const RootOpen = createContext<boolean | null>(null);
export const LayerRoot = RootOpen.Provider;
export function useLayerRootOpen(): boolean {
  const open = useContext(RootOpen);
  if (open === null) throw new Error("a modal's content is drawn outside its root");
  return open;
}

/**
 * Layers opened so far. Radix hands focus back from a timer after a layer
 * closes, and under load that timer runs after the next layer opened and closed;
 * comparing this count at close and at hand-back tells a late hand-back that a
 * newer layer owns the keyboard now.
 */
let layersOpened = 0;

/** On an element whose focus a finger's close gave back: `focus-visible:` draws nothing on it (`index.css`). */
const QUIET = "data-focus-quiet";
/** What draws its focus however it came by it: its ring says where the words go. */
const WRITTEN_IN = "input, textarea, select, [contenteditable='true']";

/** Whether a finger or a pen pressed last, with no key since. */
let byFinger = false;
/** The one element that holds a finger's quiet focus now. */
let quieted: HTMLElement | null = null;

function endQuiet() {
  quieted?.removeAttribute(QUIET);
  quieted = null;
}

if (typeof window !== "undefined") {
  // For the page's life: the press or key that counts comes before the layer it closes is done closing, and may come before it opened.
  window.addEventListener("pointerdown", (event) => { byFinger = event.pointerType === "touch" || event.pointerType === "pen"; }, { capture: true, passive: true });
  window.addEventListener("keydown", () => { byFinger = false; endQuiet(); }, true);
  // The app going behind another says so too, and what held the focus still holds it.
  window.addEventListener("focusout", (event) => { if (event.target === quieted && document.activeElement !== quieted) endQuiet(); }, true);
}

/**
 * Leaves the ring off `target`, which a close just focused, where a finger closed the layer: a script's focus does not say who asked for
 * it, and the iPhone's web view draws the ring for every one of them. The next key, or the focus moving on, ends it.
 */
function quietAfterFinger(target: HTMLElement) {
  if (!byFinger || document.activeElement !== target || target.matches(WRITTEN_IN)) return;
  endQuiet();
  quieted = target;
  target.setAttribute(QUIET, "");
}

/**
 * The element that held the keyboard when a layer opened, so closing it can
 * hand the keyboard back through `restoreFocus`, which knows that a terminal
 * is focused through its pane rather than through a stale textarea.
 * A layer whose owner names where the keyboard goes (Overview's own return
 * target or a context-menu target) passes `named`. An optional retained surface
 * still holding focus does not count as the keyboard having moved on, and the
 * same late hand-back guard applies. A finger that closed the layer leaves no
 * ring on what takes the focus back; a key does.
 */
export function useReturnFocus(open: boolean, named?: { target: () => HTMLElement | null; within?: () => HTMLElement | null }) {
  const previous = useRef<HTMLElement | null>(null);
  const wasOpen = useRef(false);
  const openedAtClose = useRef<number | null>(null);
  // Read on the render that opens the layer, before Radix moves focus into it;
  // Radix hands focus back after a timeout, so the value must outlive the close.
  if (open && !wasOpen.current && typeof document !== "undefined") {
    previous.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  }
  wasOpen.current = open;
  // Layout cleanups of what a commit removes run before the layout effects of what it adds, so a layer
  // replacing another in one commit counts as opened after the other closed. A modal's content part
  // passes its root's open state (`useLayerRootOpen`) and a menu its own, so either closes by `open`
  // turning false or by unmounting while open.
  useLayoutEffect(() => {
    if (!open) return;
    layersOpened += 1;
    openedAtClose.current = null;
    return () => {
      openedAtClose.current = layersOpened;
    };
  }, [open]);
  return useCallback((event: Event) => {
    const target = named ? named.target() : previous.current;
    if (!target && !named) return;
    event.preventDefault();
    if (!target) return;
    // A layer opened after this one closed holds the keyboard, or hands it back
    // itself; taking it here would undo that, whichever timer ran first.
    if (openedAtClose.current !== null && openedAtClose.current !== layersOpened) return;
    // Radix hands focus back a tick after the layer closed; an item that
    // moved the keyboard on purpose in the meantime (Rename's inline field)
    // keeps it, since taking it back would blur and commit that field. A
    // surface around the target (a dialog's focus trap, which takes the
    // keyboard when the closed layer's focused element leaves) is a fallback.
    const now = document.activeElement;
    if (now instanceof HTMLElement && now !== document.body && now.isConnected && !now.contains(target) && !named?.within?.()?.contains(now)) return;
    returnKeyboardFocus(() => restoreFocus(target));
    quietAfterFinger(target);
  }, []);
}
