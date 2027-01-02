// A long message folded (Doop 16): words that run past seven lines show six, the sixth fading, with `더 보기` under them;
// unfolded they end with `접기`. What a person wrote or an outside writer posted folds (the operator's words, a connection's
// or an automation's post) and what a bot called into another's room answers there, never the bot's own answer, on the
// desktop and the phone, measured by the lines they take where they stand, so a narrow column folds what a wide one shows whole.

import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";

/** More lines than this fold; a message of exactly this many shows whole, since folding it would hide a single line. */
export const FOLD_PAST = 7;
/** The lines a folded message shows, its last one fading. */
export const FOLDED_LINES = 6;

/** A message's fold: past seven lines, six shown. */
const MESSAGE_LINES = { past: FOLD_PAST, shown: FOLDED_LINES } as const;

/**
 * The words in `children`, folded past `lines.past` lines to `lines.shown` (a message's seven and six by default; an
 * automation card's 할 일 two and two). `found`: a find lit something in it, which unfolds it so the hit shows. A press on
 * `접기` brings the folded form back; `size="caption"` draws that press in a card line's caption size.
 */
export function FoldedWords({ found = false, lines = MESSAGE_LINES, size = "body", touch = false, children }: { found?: boolean; lines?: { past: number; shown: number }; size?: "body" | "caption"; /** The phone's: the press reaches a finger's height, its words where they stood. */ touch?: boolean; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const outer = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const [whole, setWhole] = useState(false);
  // The height of one line while the words run past `FOLD_PAST` lines, else null: what they hold, read again as it grows or the column moves.
  const [line, setLine] = useState<number | null>(null);
  useLayoutEffect(() => {
    const box = outer.current;
    const words = inner.current;
    if (!box || !words) return undefined;
    const measure = () => {
      // Words that take no height (not laid out yet) run past no line; the observer measures them again once they grow.
      if (!words.scrollHeight) return setLine(null);
      const style = getComputedStyle(box);
      const height = Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) * 1.2;
      setLine(words.scrollHeight > height * lines.past + 1 ? height : null);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(words);
    return () => observer.disconnect();
  }, [lines.past]);
  const folded = line !== null && !whole && !found;
  return (
    <div className="flex min-w-0 flex-col items-start" data-folded-words={line === null ? undefined : folded ? "folded" : "open"}>
      <div ref={outer} className={cn("min-w-0 self-stretch", folded && "overflow-hidden mask-b-from-80%")} style={folded ? { maxHeight: line * lines.shown } : undefined}>
        <div ref={inner} className="min-w-0">{children}</div>
      </div>
      {line !== null && !found ? (
        <Button variant="text" size="inline" className={cn("font-medium text-subtle-foreground", size === "caption" ? "mt-xxs text-caption" : "mt-xs text-body", touch && "-mt-xs -mb-sm min-h-(--size-touch-target) min-w-(--size-touch-target) justify-start")} aria-expanded={!folded} onClick={() => setWhole(folded)} data-folded-words-toggle={folded ? "more" : "less"}>
          {t(folded ? "desk.list.postMore" : "desk.list.postLess")}
        </Button>
      ) : null}
    </div>
  );
}
