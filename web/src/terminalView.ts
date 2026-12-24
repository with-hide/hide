// Where a pane's screen stands in its history, as the pane's holder says it.
//
// The pane keeps no scrollback: the holder redraws its viewport in place, so
// the screen alone cannot say which history row a screen row is, or whether
// the program takes the pointer. The holder says both in its own escape
// sequence (`VIEW_OSC` in `hide-holder/src/encode.rs`):
// `ESC ] 7721 ; <top> ; <bottom> ; <flags> ESC \`, the history row the
// screen's top row is and the most it can be, counted from the oldest row the
// holder keeps, and flags bit 0 when the program takes pointer events, bit 1
// while the alternate screen shows and bit 2 while the holder's parser
// measures text code point by code point (the program turned grapheme
// clustering, mode 2027, off). Every full frame carries it ahead of its cells
// and a delta carries it again only when it moved. A program's own output
// never reaches this stream, since the holder draws frames from what it parsed.
//
// The terminal measures what follows as the parser does: by grapheme cluster
// (the grapheme addon's `15-graphemes`), so an emoji with U+FE0F or a ZWJ
// sequence takes the two cells the holder gave it, or with bit 2 code point
// by code point (`11`, the Unicode 11 addon), so the frame is never wider
// than the holder's screen (with-hide/hide issue 3900).
//
// The answer is unknown (null) until a frame said it: a holder built before
// it says nothing.

/** The private OSC the holder writes for where its screen stands. */
export const VIEW_OSC = 7721;

/** Where the screen stands, what the program asked of the pointer and how the holder measures text. */
export type View = { top: number; bottom: number; mouse: boolean; alternate: boolean; clustered: boolean };

/** The width providers `terminals.ts` registers, by how the holder measures text. */
const CLUSTERED = "15-graphemes";
const PER_CODE_POINT = "11";

/** The view in an OSC's data, or null when it is not one the holder writes. */
export function parseView(data: string): View | null {
  const match = /^(\d{1,20});(\d{1,20});([0-7])$/.exec(data);
  if (!match) return null;
  const top = Number(match[1]);
  const bottom = Number(match[2]);
  if (!Number.isSafeInteger(top) || !Number.isSafeInteger(bottom) || top > bottom) return null;
  const flags = Number(match[3]);
  return { top, bottom, mouse: (flags & 1) !== 0, alternate: (flags & 2) !== 0, clustered: (flags & 4) === 0 };
}

/** The parts of xterm the view is read through and applied to. */
type Followed = {
  parser: { registerOscHandler(ident: number, callback: (data: string) => boolean | Promise<boolean>): { dispose(): void } };
  unicode: { activeVersion: string };
};

const followed = new WeakMap<Followed, { view: View | null }>();

/** Reads the view a terminal is sent from now on, as its parser meets it in the stream, and measures the cells after it as the holder does. */
export function followView(term: Followed): void {
  const state = { view: null as View | null };
  followed.set(term, state);
  term.parser.registerOscHandler(VIEW_OSC, (data) => {
    state.view = parseView(data);
    const widths = state.view?.clustered === false ? PER_CODE_POINT : CLUSTERED;
    if (term.unicode.activeVersion !== widths) term.unicode.activeVersion = widths;
    return true;
  });
}

/** The view the terminal was last sent, or null. */
export function terminalView(term: Followed): View | null {
  return followed.get(term)?.view ?? null;
}

/** Forgets it, as a terminal reset forgets its screen. */
export function forgetView(term: Followed): void {
  const state = followed.get(term);
  if (state) state.view = null;
}
