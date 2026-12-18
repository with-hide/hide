// A long message folded (Doop 16): words that run past seven lines show six, the sixth fading, with `더 보기` under them;
// unfolded they end with `접기`. The operator's words, a post's and the bot's answer fold alike, on the desktop and the
// phone, measured by the lines they take where they stand, so a narrow column folds what a wide one shows whole.

import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";

/** More lines than this fold; a message of exactly this many shows whole, since folding it would hide a single line. */
export const FOLD_PAST = 7;
/** The lines a folded message shows, its last one fading. */
export const FOLDED_LINES = 6;

/**
 * The words in `children`, folded past `FOLD_PAST` lines. `open`: it starts unfolded (an answer the operator watched being
 * written, which never folds under the eye reading it); `found`: a find lit something in it, which unfolds it so the hit
 * shows. A press on `접기` brings the folded form back.
 */
export function FoldedWords({ open = false, found = false, className, children }: { open?: boolean; found?: boolean; className?: string; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const outer = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const [whole, setWhole] = useState(open);
  // The height of one line while the words run past `FOLD_PAST` lines, else null: what they hold, read again as it grows or the column moves.
  const [line, setLine] = useState<number | null>(null);
  useLayoutEffect(() => {
    const box = outer.current;
    const words = inner.current;
    if (!box || !words) return undefined;
    const measure = () => {
      const style = getComputedStyle(box);
      const height = Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) * 1.2;
      setLine(words.scrollHeight > height * FOLD_PAST + 1 ? height : null);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(words);
    return () => observer.disconnect();
  }, []);
  const folded = line !== null && !whole && !found;
  return (
    <div className={cn("flex min-w-0 flex-col items-start", className)} data-folded-words={line === null ? undefined : folded ? "folded" : "open"}>
      <div ref={outer} className={cn("min-w-0 self-stretch", folded && "overflow-hidden mask-b-from-80%")} style={folded ? { maxHeight: line * FOLDED_LINES } : undefined}>
        <div ref={inner} className="min-w-0">{children}</div>
      </div>
      {line !== null && !found ? (
        <Button variant="text" size="inline" className="mt-xs text-body font-medium text-subtle-foreground" aria-expanded={!folded} onClick={() => setWhole(folded)} data-folded-words-toggle={folded ? "more" : "less"}>
          {t(folded ? "desk.list.postMore" : "desk.list.postLess")}
        </Button>
      ) : null}
    </div>
  );
}
