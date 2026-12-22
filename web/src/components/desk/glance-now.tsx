import type { TFunction } from "i18next";
import { ListIcon } from "lucide-react";
import type { DeskJob } from "../../desk";
import type { NowPart, NowSection } from "../../deskNow";
import type { DeskThreadRow } from "../../snapshot";
import type { ThreadPages } from "../../useThreadPages";
import { useInterfaceTranslation } from "../../i18n/client";
import { agentGroupTitle } from "../../navigation";
import { BadgeMarks } from "../status-badge";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";
import { ReadState } from "./threads-list";
import { CountedName, GlanceGroup, GlanceMore, MoreLine } from "./glance-panel";
import { ThreadRow, type ThreadRowPresses } from "./thread-row";

/** A group's number as it is drawn: `12+` while there can be more of them. */
const countWords = (part: NowPart): string => `${part.count}${part.atLeast ? "+" : ""}`;

const groupWords = (part: NowPart, t: TFunction<"translation">): string => `${t("desk.now.count", { group: agentGroupTitle(part.group, t), count: part.count })}${part.atLeast ? "+" : ""}`;

/** The counts in words, for a control's name: `내 차례 2, 읽을 것 1, 작업 중 3`. */
function useNowWords(parts: readonly NowPart[]): string {
  const { t } = useInterfaceTranslation();
  return parts.map((part) => groupWords(part, t)).join(", ");
}

/**
 * The room head's counts (operator decision 2026-12-10, thread #85, Doop ⑤ 1): one pill, each group that holds a
 * thread as its dot and number in the sidebar's order, 내 차례, 읽을 것, 작업 중; a press brings 개요 to the right at its
 * top, where those threads stand (contract B19). Nothing is drawn while every count is 0. `phone`: the one door to the bot's threads
 * there, so it always stands, at rest as a list mark with no number, and its press reaches a finger's height.
 */
export function NowButton({ parts, size = "desktop", onOpen }: { parts: readonly NowPart[]; size?: "desktop" | "phone"; /** None in a picture of the room, which nothing presses. */ onOpen?: () => void }) {
  const { t } = useInterfaceTranslation();
  const words = useNowWords(parts);
  const marks = <BadgeMarks parts={parts.map((part) => ({ state: part.mark as "turn" | "done" | "going", mark: part.mark, count: countWords(part) }))} />;
  if (size === "phone") {
    return (
      <Button variant="ghost" className="h-auto min-h-(--size-touch-target) px-none py-none hover:bg-transparent" aria-label={[words, t("mobile.bots.threads")].filter(Boolean).join(", ")} data-desk-head-now={parts.map((part) => `${part.group}:${part.count}`).join(" ")} onClick={onOpen}>
        <span className="flex h-(--size-control-lg) items-center gap-sm rounded-full border border-border px-md font-mono text-body font-normal tabular-nums text-subtle-foreground">
          {parts.length > 0 ? marks : <ListIcon aria-hidden="true" className="size-(--size-icon)" />}
        </span>
      </Button>
    );
  }
  if (parts.length === 0) return null;
  return (
    <Hint label={`${words} · ${t("desk.now.open")}`}>
      <Button variant="outline" size="sm" aria-label={`${words}, ${t("desk.now.open")}`} className="h-(--size-control-compact) gap-sm rounded-full px-sm font-mono text-caption font-normal tabular-nums text-subtle-foreground" data-desk-head-now={parts.map((part) => `${part.group}:${part.count}`).join(" ")} onClick={onOpen}>
        {marks}
      </Button>
    </Hint>
  );
}

/**
 * What goes on now, at 개요's top (contract B19, mission-168 frame 17): the bot's threads in 내 차례, then 읽을 것, then 작업 중,
 * as the core put them in groups and counted them, newest first, one list under `지금 n`, each row's mark saying its group;
 * nothing is drawn while none goes on (`RecentThreads` stands there). 읽을 것 can hold more than the window was sent rows of (`rest`): `› n개 더`, after its
 * rows, lists them.
 */
export function NowList({ sections, rest = null, conversation, jobs, presses }: {
  sections: readonly NowSection[];
  /** The reading of 읽을 것 past the window's rows; none in a picture of the room. */
  rest?: { pages: ThreadPages; /** Every one of them was read. */ whole: boolean; onMore: () => void } | null;
  /** The bot's lasting conversation, by its inner number. */
  conversation: number | null;
  /** Desk's cards, which a reply that is a session's card names. */
  jobs: Readonly<Record<string, DeskJob>>;
  presses: ThreadRowPresses;
}) {
  const { t } = useInterfaceTranslation();
  if (sections.length === 0) return null;
  const count = sections.reduce((sum, section) => sum + section.count, 0);
  const more = sections.some((section) => section.atLeast);
  const words = `${count}${more ? "+" : ""}`;
  return (
    <GlanceGroup name={<CountedName phrase={(options) => t("desk.glance.now", options)} count={count} shown={words} />} label={sections.map((section) => groupWords(section, t)).join(", ")} data-desk-now-count={words}>
      {sections.map((section) => (
        <div key={section.group} className="contents" data-desk-now-group={section.group}>
          {section.lines.map((line) => <ThreadRow key={line.thread} thread={line.thread} row={line.row} ask={line.ask} jobs={jobs} numbered={line.thread !== conversation} presses={presses} />)}
          {section.group === "done" && rest && !rest.whole && (section.atLeast || section.count > section.lines.length) ? (
            rest.pages.state === "ready" ? <MoreLine label={section.atLeast ? t("desk.list.postMore") : t("desk.glance.more", { count: section.count - section.lines.length })} open={false} onToggle={rest.onMore} data="reads" /> : <ReadState pages={rest.pages} empty={null} />
          ) : null}
        </div>
      ))}
    </GlanceGroup>
  );
}

/** How many threads 개요 lists while none goes on. */
export const RECENT_THREADS = 3;

/**
 * What stands in `지금 n`'s place while nothing goes on (operator 2026-12-22): the threads that moved last, the way back
 * into what was talked about, with `모두 n ›` to the 스레드 tab. Nothing is drawn for a bot with no thread over.
 */
export function RecentThreads({ rows, total, jobs, presses, onAll }: { rows: readonly DeskThreadRow[]; /** How many threads the bot has, none before the core counts them. */ total: number | null; jobs: Readonly<Record<string, DeskJob>>; presses: ThreadRowPresses; onAll: () => void }) {
  const { t } = useInterfaceTranslation();
  if (rows.length === 0) return null;
  const name = t("desk.glance.recent");
  return (
    <GlanceGroup name={name} label={name} end={total !== null && total > rows.length ? <GlanceMore label={t("desk.glance.recentAll", { count: total })} onOpen={onAll} data-desk-glance-recent-all={total} /> : null} data-desk-glance-recent={rows.length}>
      {rows.map((row) => <ThreadRow key={row.number} thread={row.number} row={row} ask={null} jobs={jobs} numbered presses={presses} />)}
    </GlanceGroup>
  );
}
