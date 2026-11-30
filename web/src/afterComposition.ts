/** What a terminal knows of a composition it is about to send, and of the input waiting behind it. */
export type Composing = { commitPending: boolean; keysWaiting: number };

/**
 * Runs `send` behind a composition xterm is about to send. xterm sends a
 * pending composition early for a key that reaches its own handler, and a
 * key or paste taken by the shell never does. macOS Chromium delivers the
 * Return that ends a Hangul syllable as a second keydown after
 * `compositionend`, so ⇧↩ right after "안녕" would reach the program as
 * "안", the newline, then "녕". The input waits one task instead, queued
 * behind xterm's send, so the syllable goes first; input sent while one
 * waits queues behind it rather than overtaking it. It is sent even if its
 * terminal went meanwhile: the key names its pane, and a pane that is gone
 * refuses it where it is handled, never silently here (with-hide/hide issue 2710).
 */
export function afterComposition(composing: Composing, send: () => void) {
  if (!composing.commitPending && composing.keysWaiting === 0) return send();
  composing.keysWaiting += 1;
  setTimeout(() => {
    composing.keysWaiting -= 1;
    send();
  }, 0);
}
