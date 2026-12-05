// A pane head's way back to the Hide Bot thread that started its session (final.html ⑤, operator 2026-12-05): `#n`
// with the bot's face, first in the turn row under the head, as the thread's head starts its second row with
// `작업공간 ↗`, its way to the panes, so the two heads point at each other.

import type { ReactNode } from "react";
import type { Actions } from "./actions";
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

/** The chip as drawn: the bot's face and `#n`, its hint naming the thread whole. */
export function PaneThreadChipView({ thread, name, face, onOpen }: { thread: number; /** `#n <title>`. */ name: string; face: ReactNode; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("panes.thread.back", { name })}>
      <Button variant="secondary" size="inline" className="h-(--size-sidebar-line-detail) shrink-0 gap-xxs rounded-xs px-xs text-micro text-foreground" aria-label={t("panes.thread.back", { name })} data-pane-thread={thread} onClick={onOpen}>
        {face}
        #{thread}
      </Button>
    </Hint>
  );
}
