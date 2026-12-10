// Which ■ Escape presses on Hide Bot's screen (mission-132, focus option 나): the one standing in the place that has
// the keyboard. A ■ answers for a place, the room's right side (`ESCAPE_PLACE`, a thread or the session beside the
// bot) or else its own composer box; the keyboard in a place answers only that place's ■, and in a composer box with
// no ■ running (the bot's box at rest) nothing. With the keyboard in no place, Escape stops the one turn running on
// screen, and does nothing while two or more run, since it cannot tell which the operator means. ⌘F reads the same place
// (`focusedPlace`): the right side finds in its thread or session, the room anywhere else in its posts (`deskFindPlace`).

/** A ■ standing on Hide Bot's screen: its press, and the place whose keyboard it answers. */
export type EscapeStop = { stop: () => void; place: () => Element | null };

/** The attribute that marks an area of Hide Bot's room whose keyboard one ■ answers, wherever in it the keyboard is. */
export const ESCAPE_PLACE = "data-escape-place";

/** The ■ Escape presses with the keyboard at `focus` (null while no element but the page's body holds it), or none. */
export function escapeStopFor(stops: readonly EscapeStop[], focus: Element | null): (() => void) | null {
  if (focus) {
    const owner = stops.findLast((held) => held.place()?.contains(focus));
    if (owner) return owner.stop;
    // A place whose ■ is not running, or a composer box at rest, owns its Escape too: it presses nothing.
    if (focus.closest(`[${ESCAPE_PLACE}], [data-desk-composer]`)) return null;
  }
  const [only, ...more] = stops;
  return only && more.length === 0 ? only.stop : null;
}

/** The place of Hide Bot's room the keyboard at `focus` stands in (`ESCAPE_PLACE`, the room's right side), or null in the room itself. */
export function focusedPlace(focus: Element | null): Element | null {
  return focus?.closest(`[${ESCAPE_PLACE}]`) ?? null;
}
