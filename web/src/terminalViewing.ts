// A terminal a window shows outside its tab: a run's in the automation screen
// (PRD automations B15) and the session's beside Desk (`터미널 ⌘J`). The
// window tells the core it shows, and tells it again well inside the core's
// hold (30 minutes), so a terminal watched for hours stays attached and open;
// leaving the view says it no longer shows.

/** How often a shown terminal is said again: the core lets a viewing go 30 minutes after it last heard it. */
export const VIEWING_REPEAT_MS = 5 * 60_000;

/** Says the terminal shows now and every `VIEWING_REPEAT_MS` after; the returned stop says it no longer does. */
export function sayViewing(say: (on: boolean) => void): () => void {
  say(true);
  const again = setInterval(() => say(true), VIEWING_REPEAT_MS);
  return () => {
    clearInterval(again);
    say(false);
  };
}
