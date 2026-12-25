import { Loader2Icon } from "lucide-react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";

/**
 * The ring beside words still on their way to the computer, gone once it took them (mission-186). `className` stands it where it takes
 * no room of the words, so they stay as they are when it goes.
 */
export function SendingRing({ on, className }: { on: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <span {...(on ? { role: "img", "aria-label": t("desk.queue.onItsWay") } : { "aria-hidden": true })} className={cn("transition-opacity duration-[calc(var(--motion-press-fade)*1s)]", !on && "opacity-0", className)} data-sending={on}>
      <Loader2Icon aria-hidden="true" className={cn("size-(--size-icon) text-muted-foreground", on && "motion-safe:animate-spin")} />
    </span>
  );
}

/** Beside a bubble of the operator's, in the room every bubble leaves at its left (`MINE_WIDTH`). */
export const RING_BESIDE = "absolute top-1/2 right-full mr-sm -translate-y-1/2";
