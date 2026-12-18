import { ChevronRightIcon } from "lucide-react";
import { useMemo } from "react";
import type { Actions } from "../../actions";
import { botThreads } from "../../deskBots";
import { threadRow } from "../../deskThreads";
import { fileOpener, madeFiles } from "../../filesTab";
import { useInterfaceTranslation } from "../../i18n/client";
import { withParticle } from "../../i18n/particle";
import type { DeskGlanceFile } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { useAgo } from "../elapsed";
import { Button } from "../ui/button";
import { ThreadMark } from "./thread-mark";

const NO_FILES: readonly DeskGlanceFile[] = [];

/**
 * The line under a bot room's file view head (frame 3; design.md Settled 5): which of the room's bot's threads opened
 * the file and when, from the core's record of the Views a thread's sessions opened (`desk_jobs.glance.files`), with
 * `스레드로 ›`, which opens that thread in the 스레드 tab. Nothing stands for a file no thread of the bot opened.
 */
export function FileOpenedBy({ device, path, actions }: { device: string; path: string; actions: Actions }) {
  const bot = useUiStore((s) => s.deskRoom.bot);
  const conversation = useShellStore((s) => botThreads(s.deskThreads, bot)?.conversation?.number ?? null);
  const files = useShellStore((s) => s.deskJobs?.glance.files ?? NO_FILES);
  const opener = useMemo(() => fileOpener(madeFiles(files, bot, conversation), device, path), [files, bot, conversation, device, path]);
  const row = useShellStore((s) => (opener ? threadRow(opener.thread, s.deskThreads) : null));
  if (!opener) return null;
  return <OpenedByLine thread={opener.thread} title={row?.title ?? null} mark={row} at={opener.at} onThread={() => actions.openDeskThread(opener.thread, bot)} />;
}

function OpenedByLine({ thread, title, mark, at, onThread }: { thread: number; title: string | null; mark: Parameters<typeof ThreadMark>[0]["row"] | null; at: number | null; onThread: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const ago = useAgo(at ?? 0);
  const who = withParticle(title ? `#${thread} ${title}` : `#${thread}`, "subject", i18n.language);
  return (
    <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md text-caption text-muted-foreground" data-desk-file-opened-by={thread}>
      {mark ? <ThreadMark row={mark} /> : null}
      <span className="min-w-0 flex-1 truncate">{at === null ? who : t("desk.files.openedBy", { who, ago })}</span>
      <Button variant="text" size="inline" className="shrink-0 gap-xxs text-caption" onClick={onThread} data-desk-file-to-thread={thread}>
        {t("desk.files.toThread")}
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
      </Button>
    </div>
  );
}
