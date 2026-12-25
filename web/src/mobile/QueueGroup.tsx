import { ChevronDownIcon, ChevronUpIcon, PlayIcon, XIcon } from "lucide-react";
import { useState } from "react";
import { QUEUE_FAILURE, QUEUE_HEAD, QUEUE_REFUSED, useUndoShown } from "../components/desk/queue-group";
import { Button } from "../components/ui/button";
import { Unfold } from "../components/ui/unfold";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { BoxFold } from "../components/desk/thread-asks";
import type { InputQueue } from "../snapshot";
import { sendQueue } from "./connection";

/**
 * The open detail's waiting words over the reply bar (PRD desk-queue D-11, B32): what the desktop's group shows and does, at the
 * phone's touch size. A paused line's `보내기` waits while the agent works, which a line under the head says, since a phone has no
 * hover to carry the hint.
 */
export function PhoneQueueGroup({ queue, working, disabled, fold }: { queue: InputQueue; working: boolean; disabled: boolean; fold: BoxFold }) {
  const { t } = useInterfaceTranslation();
  const [shut, setShut] = useState(false);
  // The phone's keyboard folds it to its head, as it does the tray over it; a press on that opens it.
  const folded = shut || fold.folded;
  const toggle = () => {
    if (fold.folded) fold.onUnfold();
    setShut(fold.folded ? false : !shut);
  };
  const undo = useUndoShown(queue.cleared ?? null);
  const { lines } = queue;
  if (lines.length === 0 && !undo) return null;
  const paused = queue.state === "paused";
  // A waiting line whose last typed words opened no turn lets the next go by ▶ too.
  const resumable = paused || queue.stalled === true;
  const head = t(QUEUE_HEAD[queue.state], { count: lines.length });
  return (
    <section aria-label={head} className={cn("mb-xs flex min-w-0 flex-col rounded-xl border border-border bg-secondary", disabled && "opacity-(--opacity-dimmed)")} data-phone-queue={queue.state} onMouseDown={(event) => event.preventDefault()}>
      {undo ? (
        <p className="flex min-w-0 items-center gap-xs px-md text-body text-muted-foreground" data-phone-queue-cleared={undo.count}>
          {t("desk.queue.cleared", { count: undo.count })} ·
          <Button variant="text-link" className="h-(--size-touch-target) px-xs text-body" disabled={disabled} onClick={() => sendQueue("restore")} data-phone-queue-restore="true">{t("desk.queue.restore")}</Button>
          {undo.refused ? <span className="text-warning" data-phone-queue-restore-refused={undo.refused}>· {t(QUEUE_REFUSED[undo.refused])}</span> : null}
        </p>
      ) : null}
      {lines.length > 0 ? (
        <>
          <div className="flex min-w-0 items-center gap-xs pl-md pr-xs">
            <Button variant="text" className="h-(--size-touch-target) min-w-0 gap-xxs px-none text-body text-foreground" aria-expanded={!folded} onClick={toggle} data-phone-queue-fold={folded ? "folded" : "open"}>
              <span className="truncate">{head}</span>
              {folded ? <ChevronDownIcon aria-hidden="true" /> : <ChevronUpIcon aria-hidden="true" />}
            </Button>
            <span className="flex-1" />
            {paused ? <Button variant="text" className="h-(--size-touch-target) px-sm text-body" disabled={disabled} onClick={() => sendQueue("clear")} data-phone-queue-clear="true">{t("desk.queue.clear")}</Button> : null}
            {resumable ? <Button size="sm" className="h-(--size-touch-target) gap-xxs rounded-full px-md" disabled={disabled} onClick={() => sendQueue("resume")} data-phone-queue-resume="true"><PlayIcon aria-hidden="true" className="fill-current" />{t("desk.queue.resume")}</Button> : null}
          </div>
          {shut ? null : <Unfold open={!fold.folded}>
          {paused && working ? <p className="px-md text-caption text-muted-foreground" data-phone-queue-later="true">{t("desk.queue.sendLater")}</p> : null}
            <ol className="flex max-h-(--size-desk-queue-list) min-w-0 flex-col overflow-y-auto pb-xs" data-phone-queue-lines={lines.length}>
              {lines.map((line, at) => (
                <li key={line.id} className="flex min-w-0 items-center gap-xs pl-md pr-xs" data-phone-queue-line={line.id}>
                  <span className="flex min-w-0 flex-1 flex-col py-xxs">
                    <span className={cn("line-clamp-2 min-w-0 whitespace-pre-wrap break-words text-body", line.sending ? "text-muted-foreground" : "text-foreground")}>{line.text}</span>
                    {line.files.length > 0 ? <span className="truncate text-caption text-muted-foreground">{line.files.join(" · ")}</span> : null}
                    {line.failure ? <span className="text-caption text-warning" data-phone-queue-failure={line.failure}>{t(QUEUE_FAILURE[line.failure])}</span> : null}
                    {queue.halted && at === 0 && !line.sending ? <span className="text-caption text-muted-foreground" data-phone-queue-halted="true">{t("mission.banner.hold.halted")}</span> : null}
                  </span>
                  {paused && !line.sending ? (
                    <Button variant="ghost" className="h-(--size-touch-target) px-sm text-body" disabled={disabled || working} onClick={() => sendQueue("send", line.id)} data-phone-queue-send={line.id}>{t("desk.queue.send")}</Button>
                  ) : null}
                  {line.sending ? null : (
                    <Button variant="ghost" size="icon" className="size-(--size-touch-target)" aria-label={t("desk.queue.remove")} disabled={disabled} onClick={() => sendQueue("remove", line.id)} data-phone-queue-remove={line.id}><XIcon aria-hidden="true" /></Button>
                  )}
                </li>
              ))}
            </ol>
          </Unfold>}
        </>
      ) : null}
    </section>
  );
}
