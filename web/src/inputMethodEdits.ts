// What an input method changes in a terminal's textarea outside a
// composition, sent to the pane's program as an edit.
//
// xterm keeps everything an input method writes in its hidden textarea until
// the line is sent, and for a key the input method takes (keyCode 229) with no
// composition open it reads the textarea one task later and sends the
// difference as if text were only ever added (`CompositionHelper`,
// `_handleAnyTextareaChanges`). An input method also changes text it already
// wrote: right after an input source switch the macOS Korean one commits the
// first jamo on its own, then replaces it with the syllable on the next key.
// xterm then sent the whole textarea, every Korean character typed since the
// line began, again after the lone jamo (with-hide/hide issue 3788). Such a
// key is taken from xterm here, and each change it makes reaches the program
// as the keys that make it: a DEL, the byte Backspace sends, for every
// character the change took away, then the characters it put in their place.

/** The DELs and text that turn `before` into `after` at the end of a line. */
function edit(before: string, after: string): string {
  let shared = 0;
  while (shared < before.length && shared < after.length && before.charCodeAt(shared) === after.charCodeAt(shared)) shared += 1;
  // A surrogate pair is one character: an edit never starts inside one.
  if (shared > 0 && (before.charCodeAt(shared - 1) & 0xfc00) === 0xd800) shared -= 1;
  return "\x7f".repeat(Array.from(before.slice(shared)).length) + after.slice(shared);
}

export type InputMethodEdits = {
  /**
   * Whether this keydown is an input method's key outside a composition, whose
   * changes to the textarea are sent from here until a key is released; xterm
   * must then not handle it. A key while a finished composition is still to be
   * sent (`commitPending`) is not taken: that send reads what the key adds
   * after the composition too (`composedText.ts`).
   */
  takes(event: KeyboardEvent, commitPending: boolean): boolean;
};

/** Follows a terminal's textarea `area` for the life of the terminal; `send` gives the program its input. */
export function followInputMethodEdits(area: HTMLTextAreaElement, send: (data: string) => void): InputMethodEdits {
  let composing = false;
  // The textarea as the program has it while a taken key is down, or null.
  let sent: string | null = null;
  // A composition's text is xterm's to send, from its start.
  area.addEventListener("compositionstart", () => {
    composing = true;
    sent = null;
  });
  area.addEventListener("compositionend", () => {
    composing = false;
  });
  area.addEventListener("input", () => {
    if (sent === null || composing) return;
    const change = edit(sent, area.value);
    sent = area.value;
    if (change) send(change);
  });
  // xterm reads text input itself again once a key is released (`_keyDownSeen`).
  area.addEventListener("keyup", () => {
    sent = null;
  });
  return {
    takes(event, commitPending) {
      sent = event.keyCode === 229 && !composing && !commitPending ? area.value : null;
      return sent !== null;
    },
  };
}
