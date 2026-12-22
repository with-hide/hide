// What an input method composes in a terminal's textarea, on its way to the
// pane it was composed in.
//
// xterm reads a finished composition one task after `compositionend`
// (`CompositionHelper`), by which time other work may have run: a press on
// another tab, a split, a project or the bot's room ends the composition and
// takes the keyboard in one task, and xterm empties the textarea as it loses
// the keyboard, so the last syllable was lost; and a page too busy to run that
// task between two syllables read some of them twice, or, at the Enter behind
// them, only the last. Composed text is sent from here instead, each
// composition once: a task after it ends as xterm does, and before a key or
// the loss of the keyboard that comes sooner. What xterm reads itself is
// dropped, so this follows the two states of its helper exactly.

import type { Composing } from "./afterComposition";

/** A composition not sent yet: where it begins in the textarea, and where its text goes. */
type Unsent<Target> = { at: number; target: Target };

/** The keys xterm leaves a composition open for: Shift, Control, Alt, CapsLock and the input method's own. */
const LEAVES_OPEN = new Set([16, 17, 18, 20, 229]);

export type ComposedText = {
  /** Before xterm handles a keydown: one that ends the composition for it sends the text first. */
  beforeKey(event: KeyboardEvent): void;
  /** As xterm sends a key itself: its read of a composition came before this, or not at all. */
  xtermsKey(): void;
  /** Whether `data` from xterm is its own read of composed text, to be dropped. */
  xtermsRead(data: string): boolean;
  /** Sends everything not sent yet and ends an open composition: the terminal is losing the keyboard. */
  leave(): void;
};

/**
 * Follows what is composed in a terminal's textarea `area` for the life of the
 * terminal. `take` names where input goes now: asked as a composition starts,
 * so a syllable begun before ⌘T still goes to the pane it was typed in.
 * Added after xterm's own listeners, so each task here runs right after xterm's.
 */
export function followComposition<Target>(
  area: HTMLTextAreaElement,
  state: Composing,
  take: () => Target,
  send: (target: Target, text: string) => void,
): ComposedText {
  /** In the order composed; the last is still open while `open`. */
  const unsent: Unsent<Target>[] = [];
  let open = false;
  /** How much of the textarea a key or a leave has sent, for an input method that ends its composition only later. */
  let sentTo = 0;
  let readDue = false;
  /** Sends every composition, or those up to `last`. */
  const flush = (last?: Unsent<Target>) => {
    for (let next = unsent.shift(); next; next = unsent.shift()) {
      const text = area.value.slice(next.at, unsent[0]?.at);
      if (text) send(next.target, text);
      if (next === last) return;
    }
    sentTo = area.value.length;
  };
  area.addEventListener("compositionstart", () => {
    unsent.push({ at: area.value.length, target: take() });
    open = true;
  });
  area.addEventListener("compositionend", () => {
    if (!open) unsent.push({ at: Math.min(sentTo, area.value.length), target: take() });
    open = false;
    const ended = unsent.at(-1)!;
    state.commitPending = true;
    setTimeout(() => {
      state.commitPending = false;
      if (unsent.includes(ended)) flush(ended);
    }, 0);
  });
  return {
    beforeKey(event) {
      if (LEAVES_OPEN.has(event.keyCode) || !(open || state.commitPending)) return;
      flush();
      open = false;
      state.commitPending = false;
      // xterm now reads the composition too, once, in this same keydown,
      // unless its own late read has just run and only the send here had not.
      readDue = true;
    },
    xtermsKey() {
      readDue = false;
    },
    xtermsRead(data) {
      if (readDue) {
        readDue = false;
        return true;
      }
      // Anything else xterm sends meanwhile, such as a reply to the program, is not in the textarea.
      return state.commitPending && area.value.includes(data);
    },
    leave() {
      if (unsent.length === 0) return;
      flush();
      area.value = "";
      sentTo = 0;
      // The browser ends no composition whose text is gone, and xterm would go on drawing it over the screen.
      if (open) {
        open = false;
        area.dispatchEvent(new CompositionEvent("compositionend"));
      }
    },
  };
}
