import { ChevronDownIcon, ChevronUpIcon, PlayIcon, XIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { QUEUE_FAILURE, QUEUE_HEAD, QUEUE_REFUSED, useUndoShown } from "../components/desk/queue-group";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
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
export function PhoneQueueGroup({ queue: held, sent, working, disabled }: { queue: InputQueue | null; sent: readonly SentMessage[]; working: boolean; disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const [folded, setFolded] = useState(false);
  const queue = held ?? NO_QUEUE;
  const undo = useUndoShown(queue.cleared ?? null);
  const { lines } = queue;
  const count = lines.length + sent.length;
  // Words said here stand in sight at the line's end, however many wait before them.
  const list = useRef<HTMLOListElement>(null);
  const newest = sent.at(-1)?.id ?? null;
  useLayoutEffect(() => {
    if (newest !== null && list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [newest]);
  if (count === 0 && !undo) return null;
  const paused = queue.state === "paused";
  // A waiting line whose last typed words opened no turn lets the next go by ▶ too.
  const resumable = paused || queue.stalled === true;
  const head = t(QUEUE_HEAD[queue.state], { count });
  return (
    <section aria-label={head} className={cn("mb-xs flex min-w-0 flex-col rounded-xl border border-border bg-secondary", disabled && "opacity-(--opacity-dimmed)")} data-phone-queue={queue.state}>
      {undo ? (
        <p className="flex min-w-0 items-center gap-xs px-md text-body text-muted-foreground" data-phone-queue-cleared={undo.count}>
          {t("desk.queue.cleared", { count: undo.count })} ·
          <Button variant="text-link" className="h-(--size-touch-target) px-xs text-body" disabled={disabled} onClick={() => sendQueue("restore")} data-phone-queue-restore="true">{t("desk.queue.restore")}</Button>
          {undo.refused ? <span className="text-warning" data-phone-queue-restore-refused={undo.refused}>· {t(QUEUE_REFUSED[undo.refused])}</span> : null}
        </p>
      ) : null}
      {count > 0 ? (
        <>
          <div className="flex min-w-0 items-center gap-xs pl-md pr-xs">
            <Button variant="text" className="h-(--size-touch-target) min-w-0 gap-xxs px-none text-body text-foreground" aria-expanded={!folded} onClick={() => setFolded(!folded)} data-phone-queue-fold={folded ? "folded" : "open"}>
              <span className="truncate">{head}</span>
              {folded ? <ChevronDownIcon aria-hidden="true" /> : <ChevronUpIcon aria-hidden="true" />}
            </Button>
            <span className="flex-1" />
            {paused ? <Button variant="text" className="h-(--size-touch-target) px-sm text-body" disabled={disabled} onClick={() => sendQueue("clear")} data-phone-queue-clear="true">{t("desk.queue.clear")}</Button> : null}
            {resumable ? <Button size="sm" className="h-(--size-touch-target) gap-xxs rounded-full px-md" disabled={disabled} onClick={() => sendQueue("resume")} data-phone-queue-resume="true"><PlayIcon aria-hidden="true" className="fill-current" />{t("desk.queue.resume")}</Button> : null}
          </div>
          {paused && working && !folded ? <p className="px-md text-caption text-muted-foreground" data-phone-queue-later="true">{t("desk.queue.sendLater")}</p> : null}
          {folded ? null : (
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
          )}
        </>
      ) : null}
    </section>
  );
}

const NO_QUEUE: InputQueue = { state: "waiting", lines: [], max: 0, full: false };
