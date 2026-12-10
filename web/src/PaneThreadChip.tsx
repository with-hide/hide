// A pane head's way back to the Hide Bot thread that started its session (final.html ⑤, operator 2026-12-05): `#n`
// with the bot's face, first in the turn row under the head, as the thread's head starts its second row with
// `작업공간 ↗`, its way to the panes, so the two heads point at each other.

import type { ReactNode } from "react";
import type { Actions } from "./actions";
import type { ThreadSource } from "./snapshot";
import { cn } from "./lib/utils";
import { BotFace } from "./components/bot-mark";
import { Button } from "./components/ui/button";
import { Hint } from "./components/ui/tooltip";
import { deskOn } from "./desk";
import { rowBotFace } from "./deskBots";
import { usePaneTurnRowMode } from "./drawnDisplay";
import { useInterfaceTranslation } from "./i18n/client";
import { useShellStore } from "./store";
import { paneThread, threadRowOf, threadTabName } from "./threadTabs";

/**
 * `#n` on the head of a session a Hide Bot thread started, on this machine or a device: a press opens that thread in
 * its bot's room. While Hide Bot is off, and on any other session, there is none. `turnRow` says where it stands: in
 * the turn row while the View menu draws one, on the head itself while it turns the row off.
 */
export function PaneThreadChip({ paneId, actions, turnRow }: { paneId: string; actions: Actions; /** Drawn in the turn row; false on the head. */ turnRow: boolean }) {
  const mode = usePaneTurnRowMode();
  const thread = useShellStore((s) => (deskOn(s.desk) ? paneThread(s.rest, s.deskJobs, paneId) : null));
  const row = useShellStore((s) => (thread === null ? null : threadRowOf(s.deskThreads, thread)));
  const desk = useShellStore((s) => s.desk);
  if (thread === null || turnRow === (mode === "off")) return null;
  // Its bot's face once this window holds the thread's row; never a bot guessed for it.
  return <PaneThreadChipView thread={thread} name={threadTabName(thread, row?.title ?? null)} face={row ? <BotFace bot={rowBotFace(row, desk)} size="badge" /> : null} onOpen={() => actions.openDeskThread(thread, row?.bot)} />;
}

/**
 * The chip as drawn: the bot's face and `#n`, its hint naming the thread whole. Where a record line names the thread it
 * came from (`ThreadSourceChip`), the bot's name stands before `#n` (`bot`), the hint says where a press goes (`label`),
 * and a thread deleted since (`gone`) is dimmed and presses nothing (PRD bot-thread-analysis D-09, D-14).
 */
export function PaneThreadChipView({ thread, name, face, bot, label, gone = false, onOpen }: { thread: number; /** `#n <title>`. */ name: string; face: ReactNode; /** The bot's name before `#n`. */ bot?: string; /** The hint and name, the pane head's `스레드로 돌아가기` when absent. */ label?: string; gone?: boolean; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const said = label ?? t("panes.thread.back", { name });
  return (
    <Hint label={said}>
      <Button variant="secondary" size="inline" className={cn("h-(--size-sidebar-line) min-w-0 shrink-0 gap-xxs rounded-sm px-xs text-caption text-foreground", gone && "cursor-default opacity-(--opacity-dimmed)")} aria-label={said} aria-disabled={gone || undefined} data-pane-thread={thread} data-thread-gone={gone || undefined} onClick={gone ? undefined : onOpen}>
        {face}
        {bot ? <span className="min-w-0 truncate">{bot}</span> : null}
        <span className="shrink-0">#{thread}</span>
      </Button>
    </Hint>
  );
}

/**
 * The Hide Bot thread a record line came from (PRD bot-thread-analysis D-09, D-10, B10, B11, B15, B17): the bot's face and
 * `<bot name> #n` where a session's line names its session, a press opening the thread in its bot's room at `item`, the
 * reply that follows it in view and lit once. Its face is the bot's as Desk lists it, Hide's once the bot is gone; a
 * thread deleted since is dimmed and opens nothing.
 */
export function ThreadSourceChip({ source, item = source.item, title = null, actions }: { source: ThreadSource; /** The item to go to, the source's own unless the line names its turn (`turn_offset`). */ item?: number; /** Its title, for the hint. */ title?: string | null; actions: Pick<Actions, "openDeskThread"> }) {
  const { t } = useInterfaceTranslation();
  const desk = useShellStore((s) => s.desk);
  const name = `${source.bot_name} ${threadTabName(source.number, title)}`;
  return (
    <PaneThreadChipView
      thread={source.number}
      name={name}
      bot={source.bot_name}
      face={<BotFace bot={rowBotFace({ bot: source.bot }, desk)} size="badge" />}
      label={t(source.gone ? "deskBots.source.gone" : "deskBots.source.open", { name })}
      gone={source.gone === true}
      onOpen={() => actions.openDeskThread(source.number, source.bot, item === undefined ? {} : { item })}
    />
  );
}
