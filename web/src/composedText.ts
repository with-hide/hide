// What an input method composes in a terminal's textarea, until the pane it
// was composed in has it.
//
// xterm reads a finished composition one task after `compositionend`
// (`CompositionHelper`), and empties the textarea the moment it loses the
// keyboard (`_handleTextAreaBlur`). A press on another tab, a split, a project
// or the bot's room ends the composition and takes the keyboard in one task,
// so xterm read an empty textarea and the last syllable was lost. A terminal
// that is left sends what it still owes here first, before the next surface
// has the keyboard, and leaves xterm nothing to send.

import type { Composing } from "./afterComposition";

/** Unsent composed text: where it begins in the textarea, and where it goes. */
type Unsent<Target> = { at: number; target: Target };

export type ComposedText<Target> = {
  /** Where `data` from xterm goes when it is the composed text, which is then sent; null when it is anything else. */
  sending(data: string): { target: Target } | null;
  /** Sends what the program has not had yet, ending a composition still open. */
  leave(): void;
};

/**
 * Follows what is composed in a terminal's textarea `area` for the life of the
 * terminal. `take` names where input goes now: asked as a composition starts,
 * so a syllable begun before ⌘T still goes to the pane it was typed in.
 * Added after xterm's own listeners, so the task that clears `commitPending`
 * runs right after xterm's send.
 */
export function followComposition<Target>(
  area: HTMLTextAreaElement,
  composing: Composing,
  take: () => Target,
  send: (target: Target, text: string) => void,
): ComposedText<Target> {
  let open: Unsent<Target> | null = null;
  let finished: Unsent<Target> | null = null;
  area.addEventListener("compositionstart", () => {
    open = { at: area.value.length, target: take() };
  });
  area.addEventListener("compositionend", () => {
    // xterm's one send carries every composition finished before it.
    finished ??= open;
    open = null;
    composing.commitPending = true;
    setTimeout(() => {
      composing.commitPending = false;
      finished = null;
    }, 0);
  });
  return {
    sending(data) {
      const unsent = finished ?? open;
      if (!unsent || !data || !area.value.startsWith(data, unsent.at)) return null;
      unsent.at += data.length;
      return { target: unsent.target };
    },
    leave() {
      const unsent = finished ?? open;
      if (!unsent) return;
      const text = area.value.slice(unsent.at);
      const unfinished = open !== null;
      finished = open = null;
      area.value = "";
      if (text) send(unsent.target, text);
      // The browser ends no composition whose text is gone, and xterm would go on drawing it over the screen.
      if (unfinished) area.dispatchEvent(new CompositionEvent("compositionend"));
    },
  };
}
