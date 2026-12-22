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
import { useAgoPast } from "../elapsed";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";

const NO_FILES: readonly DeskGlanceFile[] = [];

/**
 * Which of the room's bot's threads opened the file, at the end of its view's path row (operator 2026-12-22): `#31 ›`,
 * whose hint says the thread's title and when, from the core's record of the Views a thread's sessions opened
 * (`desk_jobs.glance.files`), and whose press opens that thread in the 스레드 tab. Nothing stands for a file no thread of
 * the bot opened, nor beside the thread that opened it.
 */
export function FileOpenedBy({ device, path, actions }: { device: string; path: string; actions: Actions }) {
  const bot = useUiStore((s) => s.deskRoom.bot);
  const beside = useUiStore((s) => s.deskRoom.thread);
  const conversation = useShellStore((s) => botThreads(s.deskThreads, bot)?.conversation?.number ?? null);
  const jobs = useShellStore((s) => s.deskJobs);
  const opener = useMemo(() => fileOpener(madeFiles(jobs?.glance.files ?? NO_FILES, bot, conversation, jobs), device, path), [jobs, bot, conversation, device, path]);
  const title = useShellStore((s) => (opener ? threadRow(opener.thread, s.deskThreads)?.title ?? null : null));
  if (!opener || opener.thread === beside) return null;
  return <OpenedByChip thread={opener.thread} title={title} at={opener.at} onThread={() => actions.openDeskThread(opener.thread, bot)} />;
}

function OpenedByChip({ thread, title, at, onThread }: { thread: number; title: string | null; at: number | null; onThread: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const ago = useAgoPast(at);
  const key = at === null ? "desk.files.openedByUntimed" : ago === null ? "desk.files.openedJustNow" : "desk.files.openedBy";
  const who = withParticle(title ? `#${thread} ${title}` : `#${thread}`, "subject", i18n.language);
  const label = `${t(key, { who, ago })} · ${t("desk.files.toThread")}`;
  return (
    <Hint label={label}>
      <Button variant="text" size="inline" className="shrink-0 gap-xxs text-caption" aria-label={label} onClick={onThread} data-desk-file-opened-by={thread}>
        #{thread}
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
      </Button>
    </Hint>
  );
}
