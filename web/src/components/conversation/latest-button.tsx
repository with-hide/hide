// The way back to a conversation's end on the phone, a session's and a bot's alike: one round `↓` over the box, there only while
// the end is out of sight.

import { ArrowDownIcon } from "lucide-react";
import { useEffect, useState, type RefObject } from "react";
import { fromEnd, goToEnd } from "../../conversationScroll";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";

/** How far the end has to be before the way back shows: past a short message or two, which a finger is quicker to pull. */
const AWAY_PX = 140;

/**
 * Stands between the conversation's scroller `box` and what is under it, over the conversation's last lines and taking no room of its own. A
 * press stands at the end at once. `beyond`: what is held ends before the conversation does, so the way back shows at its end too, and
 * `onLatest` reads the newest.
 */
export function LatestButton({ box, beyond = false, onLatest }: { box: RefObject<HTMLElement | null>; beyond?: boolean; onLatest?: () => void }) {
  const { t } = useInterfaceTranslation();
  const [away, setAway] = useState(false);
  useEffect(() => {
    const element = box.current;
    if (!element) return undefined;
    const read = () => setAway(fromEnd(element) > AWAY_PX);
    read();
    element.addEventListener("scroll", read, { passive: true });
    return () => element.removeEventListener("scroll", read);
  }, [box]);
  const press = () => {
    goToEnd(box.current);
    onLatest?.();
  };
  const shown = away || beyond;
  return (
    <div className="relative z-10 h-0 shrink-0" aria-hidden={!shown}>
      <Button
        variant="ghost" size="icon" aria-label={t("shell.conversationLatest")} tabIndex={shown ? undefined : -1} onClick={press} data-thread-latest={shown ? "true" : undefined}
        className={cn("absolute bottom-sm left-1/2 size-(--size-touch-target) -translate-x-1/2 rounded-full bg-popover text-foreground shadow-overlay transition-[opacity,translate] duration-[calc(var(--motion-press-fade)*1s)] ease-glide motion-reduce:transition-none", !shown && "pointer-events-none translate-y-md opacity-0")}
      >
        <ArrowDownIcon aria-hidden="true" className="size-(--size-icon-lg)" />
      </Button>
    </div>
  );
}
