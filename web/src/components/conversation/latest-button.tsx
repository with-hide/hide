// The way back to a conversation's end on the phone, a session's and a bot's alike: one round `↓` over the box, there only while
// the end is out of sight.

import { ArrowDownIcon } from "lucide-react";
import { useEffect, useRef, useState, type RefObject } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { useReducedMotion } from "../../lib/useReducedMotion";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";

/** How far the end has to be before the way back shows: past a short message or two, which a finger is quicker to pull. */
const AWAY_PX = 140;
/** The most the way back glides, in views of the conversation; from further it starts this far from the end. */
const GLIDE_VIEWS = 3;

/**
 * Stands between the conversation's scroller `box` and what is under it, over the conversation's last lines and taking no room of its
 * own. A press lets go of the place that was held (`onLeave`) and glides to the end; rows measured on the way move the end, so it
 * goes on to where the end is now, until it is there or a finger takes the conversation. `beyond`: what is held ends before the
 * conversation does, so the way back shows at its end too and a press reads the newest instead (`onLatest`).
 */
export function LatestButton({ box, beyond = false, onLeave, onLatest }: { box: RefObject<HTMLElement | null>; beyond?: boolean; onLeave: () => void; onLatest: () => void }) {
  const { t } = useInterfaceTranslation();
  const still = useReducedMotion();
  const [away, setAway] = useState(false);
  const gliding = useRef(false);
  const glide = (element: HTMLElement) => element.scrollTo({ top: element.scrollHeight, behavior: still ? "auto" : "smooth" });
  // Watched anew after each drawing, as what the box holds comes and goes with what is read. Its sizes are heard after the
  // conversation put its own end back in view (observers are told in the order they were made), so a message that arrives there
  // never flashes the button.
  useEffect(() => {
    const element = box.current;
    if (!element || typeof ResizeObserver === "undefined") return undefined;
    const read = () => {
      const left = element.scrollHeight - element.scrollTop - element.clientHeight;
      if (left <= 1) gliding.current = false;
      setAway(left > AWAY_PX && !gliding.current);
    };
    const letGo = () => { gliding.current = false; };
    const sized = new ResizeObserver(() => {
      read();
      if (gliding.current) glide(element);
    });
    for (const one of [element, ...element.children]) sized.observe(one);
    element.addEventListener("scroll", read, { passive: true });
    element.addEventListener("touchstart", letGo, { passive: true });
    return () => {
      sized.disconnect();
      element.removeEventListener("scroll", read);
      element.removeEventListener("touchstart", letGo);
    };
  });
  const press = () => {
    if (beyond) return onLatest();
    const element = box.current;
    if (!element) return;
    onLeave();
    const from = element.scrollHeight - element.clientHeight * (GLIDE_VIEWS + 1);
    if (element.scrollTop < from) element.scrollTop = from;
    gliding.current = true;
    setAway(false);
    glide(element);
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
