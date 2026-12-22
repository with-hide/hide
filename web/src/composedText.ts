// What an input method composes in a terminal's textarea, on its way to the
// pane it was composed in.
//
// xterm reads a finished composition one task after `compositionend`
// (`CompositionHelper`), by which time other work may have run: a press on
// another tab, a split, a project or the bot's room ends the composition and
// takes the keyboard a few milliseconds later, less than a busy page needs to
// run that task, and xterm empties the textarea as it loses the keyboard, so
// the last syllable was lost; and a page too busy to run it between two
// syllables read some of them twice, or, at the Enter behind them, only the
// last. Here the one method xterm reads composed text in is replaced, so xterm
// never reads it: each composition is sent once, a task after it ends, and
// before a key, a paste or the loss of the keyboard that comes sooner.

import type { Terminal } from "@xterm/xterm";

/** The parts of xterm's `CompositionHelper` this stands in for. It has no public name for any of them. */
type Helper = {
  /** Set by xterm at `compositionstart`: its composition view is drawn. */
  _isComposing: boolean;
  /** Has xterm's keydown end what is unsent before the key, and leave an input method's own keys alone. */
  _isSendingComposition: boolean;
  _compositionView: HTMLElement;
  /** Ends the composition: at `compositionend` with `wait`, for a key that comes ahead of it without. */
  _finalizeComposition(wait: boolean): void;
};

function compositionHelper(term: Terminal): Helper {
  const helper = (term as unknown as { _core?: { _compositionHelper?: Partial<Helper> } })._core?._compositionHelper;
  if (typeof helper?._finalizeComposition !== "function" || typeof helper._isComposing !== "boolean" || typeof helper._isSendingComposition !== "boolean" || !helper._compositionView) {
    throw new Error("xterm's CompositionHelper changed: composedText.ts has to be read against it");
  }
  return helper as Helper;
}

/** A composition not sent yet: where it begins in the textarea, and where its text goes. */
type Unsent<Target> = { at: number; target: Target };

export type ComposedText = {
  /** Whether a composition has ended and is not sent. */
  readonly pending: boolean;
  /** Sends what has ended, ahead of an input that does not reach xterm's own keydown. */
  sendEnded(): void;
  /** Sends everything not sent yet and ends an open composition: the textarea is about to be emptied. */
  leave(): void;
};

/**
 * Sends what is composed in an opened terminal, for its life. `take` names
 * where input goes now: asked as a composition starts, so a syllable begun
 * before ⌘T still goes to the pane it was typed in.
 */
export function followComposition<Target>(
  term: Terminal,
  area: HTMLTextAreaElement,
  take: () => Target,
  send: (target: Target, text: string) => void,
): ComposedText {
  const helper = compositionHelper(term);
  /** In the order composed; the last is still open while xterm is composing. */
  const unsent: Unsent<Target>[] = [];
  /** How much of the textarea a key or a leave has sent, for an input method that ends its composition only later. */
  let sentTo = 0;
  /** The last composition that ended, among those not sent. */
  const lastEnded = () => unsent.at(helper._isComposing ? -2 : -1);
  const settle = () => { helper._isSendingComposition = !!lastEnded(); };
  /** Sends every composition, or those up to `last`. */
  const flush = (last?: Unsent<Target>) => {
    for (let next = unsent.shift(); next; next = unsent.shift()) {
      const text = area.value.slice(next.at, unsent[0]?.at);
      if (text) send(next.target, text);
      if (next === last) break;
    }
    if (unsent.length === 0) sentTo = area.value.length;
    settle();
  };
  area.addEventListener("compositionstart", () => {
    unsent.push({ at: area.value.length, target: take() });
  });
  helper._finalizeComposition = (wait) => {
    const open = helper._isComposing;
    helper._compositionView.classList.remove("active");
    helper._isComposing = false;
    if (!wait) return flush();
    if (!open) unsent.push({ at: Math.min(sentTo, area.value.length), target: take() });
    settle();
    // The textarea may hold the final text only once this event is over.
    const ended = unsent.at(-1)!;
    setTimeout(() => {
      if (unsent.includes(ended)) flush(ended);
    }, 0);
  };
  return {
    get pending() { return !!lastEnded(); },
    sendEnded() {
      const ended = lastEnded();
      if (ended) flush(ended);
    },
    leave() {
      if (unsent.length === 0) return;
      // The browser ends no composition whose text is gone, and whoever else follows it would wait for its end.
      if (helper._isComposing) area.dispatchEvent(new CompositionEvent("compositionend"));
      flush();
      area.value = "";
      sentTo = 0;
    },
  };
}
