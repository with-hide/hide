/**
 * The fill a message lights with once when it is gone to, a quoted post pressed or a tray's question or running work
 * pressed, in a Hide Bot thread and a session's conversation alike: the accent at `--opacity-subtle-fill`, fading back over
 * `--motion-quote-found` (`animate-quote-found`), behind the message's words, which its parent holds as `relative
 * isolate`. `press` keys it, so each press lights it again from the start, even while it is still lit; `onEnd` is
 * called once it has faded.
 */
export function FoundWash({ press, onEnd }: { press: number; onEnd?: () => void }) {
  return <span key={press} aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10 animate-quote-found rounded-md" data-found-wash="true" onAnimationEnd={onEnd} />;
}
