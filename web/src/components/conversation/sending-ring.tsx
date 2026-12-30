import { Loader2Icon } from "lucide-react";
import { Button } from "../ui/button";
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

/**
 * What the person can do with words said here that wait: send them now, off (`onSend` null) with no link to send them over, or take them
 * back to the field, which is all for words whose files are gone (`sends` false). `unsure`: nobody can say whether they arrived.
 * `goes`: they go by themselves, so the ring stays and there is only the way back; its count is how many of their files are in, while
 * those go up again.
 */
export type SentChoice = { sends: boolean; onSend: (() => void) | null; onBack: () => void; unsure: boolean; goes?: { in: number; of: number } | null };

/** Whether words this screen drew itself are still on their way to the computer. */
export const onItsWay = (sending: boolean | SentChoice): boolean => sending === true || (typeof sending === "object" && sending.goes !== undefined);

/** Under the bubble of words that wait: how their files come along, `보내기` and `되돌리기`, each a finger's height. */
export function SentChoiceRow({ choice }: { choice: SentChoice }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex max-w-full flex-wrap items-center justify-end gap-x-md text-body text-muted-foreground" data-sent-asks={choice.goes !== undefined ? "waits" : choice.unsure ? "unsure" : "true"}>
      {choice.unsure ? <span className="min-w-0 break-keep">{t("mobile.kept.unsure")}</span> : null}
      {choice.goes ? <span className="min-w-0 text-right break-keep" role="status" data-sent-files={`${choice.goes.in}/${choice.goes.of}`}>{t("mobile.attach.again", choice.goes)}</span> : null}
      <span className="flex gap-md">
        {choice.sends ? <Button variant="text-link" className="h-(--size-touch-target) px-xs text-body text-foreground" disabled={choice.onSend === null} onClick={choice.onSend ?? undefined} data-sent-send="true">{t("mobile.send")}</Button> : null}
        <Button variant="text-link" className="h-(--size-touch-target) px-xs text-body" onClick={choice.onBack} data-sent-back="true">{t("mobile.kept.back")}</Button>
      </span>
    </div>
  );
}
