import { ChevronDownIcon, ChevronUpIcon, PlayIcon, XIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { QUEUE_FAILURE, QUEUE_HEAD, QUEUE_REFUSED, useUndoShown } from "../components/desk/queue-group";
import { Button } from "../components/ui/button";
import { Unfold } from "../components/ui/unfold";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { BoxFold } from "../components/desk/thread-asks";
import type { InputQueue } from "../snapshot";
import { SendingRing } from "../components/conversation/sending-ring";
import { sendQueue } from "./connection";
import type { SentMessage } from "./sentWords";

/**
 * The open detail's waiting words over the reply bar (PRD desk-queue D-11, B32): what the desktop's group shows and does, at the
 * phone's touch size. A paused line's `보내기` waits while the agent works, which a line under the head says, since a phone has no
 * hover to carry the hint. `sent` are the words this phone sent into it that the computer's line does not hold yet, last and with a
 * ring where a line has its `✕`, since nothing can take them out before it does.
 */
export function PhoneQueueGroup({ queue: held, sent, working, disabled, fold }: { queue: InputQueue | null; sent: readonly SentMessage[]; working: boolean; disabled: boolean; fold: BoxFold }) {
  const { t } = useInterfaceTranslation();
  const [shut, setShut] = useState(false);
  const queue = held ?? NO_QUEUE;
  // On the phone it stands folded to its head, as the tray over it does; a press on that opens it.
  const folded = shut || fold.folded;
  const toggle = () => {
    if (fold.folded) fold.onUnfold();
    setShut(fold.folded ? false : !shut);
  };
  const undo = useUndoShown(queue.cleared ?? null);
  const { lines } = queue;
  const count = lines.length + sent.length;
  // Words said here stand in sight at the line's end, however many wait before them.
  const list = useRef<HTMLOListElement>(null);
  const last = sent.at(-1);
  const newest = last?.id ?? null;
  useLayoutEffect(() => {
    if (newest !== null && list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [newest]);
  if (count === 0 && !undo) return null;
  const paused = queue.state === "paused";
  // A waiting line whose last typed words opened no turn lets the next go by ▶ too.
  const resumable = paused || queue.stalled === true;
  const head = t(QUEUE_HEAD[queue.state], { count });
  // Folded, the head says the newest words too, so words just sent are in sight where they were written.
  const kept = fold.folded ? (last ?? lines.at(-1)) : undefined;
  return (
    <section aria-label={head} className={cn("mb-xs flex min-w-0 flex-col rounded-xl border border-border bg-secondary", disabled && "opacity-(--opacity-dimmed)")} data-phone-queue={queue.state} onMouseDown={(event) => event.preventDefault()}>
      {undo ? (
        <p className="flex min-w-0 items-center gap-xs px-md text-body text-muted-foreground" data-phone-queue-cleared={undo.count}>
          {t("desk.queue.cleared", { count: undo.count })} ·
          <Button variant="text-link" className="h-(--size-touch-target) px-xs text-body" disabled={disabled} onClick={() => sendQueue("restore")} data-phone-queue-restore="true">{t("desk.queue.restore")}</Button>
          {undo.refused ? <span className="text-warning" data-phone-queue-restore-refused={undo.refused}>· {t(QUEUE_REFUSED[undo.refused])}</span> : null}
        </p>
      ) : null}
      {count > 0 ? (
        <>
          <div className={cn("@container flex min-w-0 items-center pr-xs text-body", paused ? "gap-xxs pl-sm" : "gap-xs pl-md")}>
            <Button variant="text" className={cn("mr-auto h-(--size-touch-target) min-w-0 shrink gap-xxs px-none text-foreground", paused && "text-caption")} aria-expanded={!folded} onClick={toggle} data-phone-queue-fold={folded ? "folded" : "open"}>
              <span className="shrink-0">{head}</span>
              {kept ? <span className="truncate text-muted-foreground"> · {kept.text}</span> : null}
              {folded ? <ChevronDownIcon aria-hidden="true" /> : <ChevronUpIcon aria-hidden="true" />}
            </Button>
            {kept && kept === last ? <SendingRing on={kept.state !== "taken"} className={cn("flex shrink-0 items-center justify-center", resumable ? "size-(--size-icon)" : "size-(--size-touch-target)")} /> : null}
            {paused ? <Button variant="text" className="h-(--size-touch-target) px-xxs text-caption" disabled={disabled} onClick={() => sendQueue("clear")} data-phone-queue-clear="true">{t("desk.queue.clear")}</Button> : null}
            {resumable ? (
              <Button size="sm" className="h-(--size-touch-target) min-w-(--size-touch-target) gap-xxs rounded-full px-sm text-caption" aria-label={t("desk.queue.resume")} disabled={disabled} onClick={() => sendQueue("resume")} data-phone-queue-resume="true">
                <PlayIcon aria-hidden="true" className="fill-current" />
                {/* Allow for the translated count, ring and, when paused, Clear all before showing the words beside Play. */}
                <span className={paused ? "hidden @min-[21em]:inline" : "hidden @min-[18em]:inline"}>{t("desk.queue.resume")}</span>
              </Button>
            ) : null}
          </div>
          {shut ? null : <Unfold open={!fold.folded}>
          {paused && working ? <p className="px-md text-caption text-muted-foreground" data-phone-queue-later="true">{t("desk.queue.sendLater")}</p> : null}
            <ol ref={list} className="flex max-h-(--size-desk-queue-list) min-w-0 flex-col overflow-y-auto pb-xs" data-phone-queue-lines={count}>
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
              {sent.map((one) => (
                <li key={`sent:${one.id}`} className="flex min-w-0 items-center gap-xs pl-md pr-xs" data-phone-queue-sent={one.id}>
                  <span className="flex min-w-0 flex-1 flex-col py-xxs">
                    <span className="line-clamp-2 min-w-0 whitespace-pre-wrap break-words text-body text-foreground">{one.text}</span>
                    {one.files.length > 0 ? <span className="truncate text-caption text-muted-foreground">{one.files.map((file) => file.name).join(" · ")}</span> : null}
                  </span>
                  <SendingRing on={one.state !== "taken"} className="flex size-(--size-touch-target) shrink-0 items-center justify-center" />
                </li>
              ))}
            </ol>
          </Unfold>}
        </>
      ) : null}
    </section>
  );
}

const NO_QUEUE: InputQueue = { state: "waiting", lines: [], max: 0, full: false };
