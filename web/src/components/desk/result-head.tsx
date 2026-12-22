// The head of a main bot's message that tells threads' results (docs/ui-behavior/hide-bot/room.md): each thread's name and
// `#n ›`, looking pressable, since it opens the thread, in place of the thread's line under the message. Several stand on one
// line that wraps. The message a thread was started from keeps its line (`ThreadLines`).

import { ChevronRightIcon } from "lucide-react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { ThreadAutoMark } from "./thread-face";

/** `titles` names the threads the screen holds a row of; one it holds none of was deleted, so its number alone stands, with nothing to open. */
export function ResultHead({ threads, titles, onOpen, size = "desk" }: { threads: readonly number[]; titles: ReadonlyMap<number, string>; onOpen: (thread: number) => void; size?: "desk" | "phone" }) {
  const { t } = useInterfaceTranslation();
  if (threads.length === 0) return null;
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-xs pt-xxs pb-xs" data-desk-result-head={threads.join(" ")}>
      {threads.map((thread) => {
        const title = titles.get(thread) ?? null;
        return (
          <Button key={thread} variant="secondary" size="sm" className={cn("max-w-full min-w-0 gap-xs text-caption", size === "phone" && "min-h-(--size-touch-target)")} aria-label={`${title ?? ""} #${thread} · ${t("autoCard.threadOpen")}`.trim()} disabled={title === null} onClick={() => onOpen(thread)} data-desk-result-thread={thread}>
            <ThreadAutoMark thread={thread} />
            {title === null ? null : <span className="min-w-0 truncate font-medium">{title}</span>}
            <span className="shrink-0 text-muted-foreground">#{thread}</span>
            {title === null ? null : <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />}
          </Button>
        );
      })}
    </div>
  );
}
