// A Hide Bot thread's list folded to its icon rail (operator decisions 2026-12-10, thread80 mockup ③, and 2026-12-12,
// mission-148 mockup v2): each group of the list in one line, centred in the rail: its mark, its number beside it, and
// on the mark's corner its state's dot, as the device rail's tile wears its mark, its words in a hint. It decides nothing
// about a state: a line draws the 볼 것 dot while a View is not looked at, and the dot of the most urgent of its sessions
// as that session's row draws it (`urgentSessions`).

import { FilesIcon, TerminalSquareIcon } from "lucide-react";
import type { ReactNode } from "react";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionCounts, missionNumber } from "../../missions";
import { pickKey, urgentSessions, type ListMission, type ListSession, type ThreadListModel } from "../../threadList";
import { MarkWithCornerDot } from "../bot-mark";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { UnseenMark } from "./desk-job-card";
import { PICKED, type ListActions, type ListPicked, type ListViews } from "./thread-list";

/** How many agent kinds 작업's line overlaps at most: the kinds of its most urgent sessions. */
const WORK_MARKS = 2;

/**
 * The rail: 볼 것 as one line with its count and one 볼 것 dot while any View is not looked at, each mission as one line
 * with its progress, and 작업's sessions as one line with their count; a mission's and 작업's dot is its most urgent
 * session's. A press on 볼 것 or 작업 unfolds the column, where each View and session has its line, in a thread's list
 * and a Workspace desk's alike (operator, 2026-12-13: a thread whose rail had no 작업 line had no press that unfolded
 * it); a mission's opens its map. The line of the session the left shows reads as picked. PR, 브라우저 and 파일 have
 * no line: they wait for the column to unfold.
 */
export function ThreadListRail({ model, views, picked, actions, onUnfold, label }: { model: ThreadListModel; views: ListViews | null; picked: ListPicked; actions: Pick<ListActions, "onMission">; /** Unfolds the column: 볼 것's line and 작업's. */ onUnfold: () => void; /** Its name for a reader, a thread's by default. */ label?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={label ?? t("desk.opened.label")} className="flex min-h-0 min-w-0 flex-1 flex-col gap-xs overflow-y-auto px-none py-sm" data-thread-list-rail={model.count}>
      {views ? <RailViews views={views} picked={picked.views} onOpen={onUnfold} /> : null}
      {model.missions.map((one) => <RailMission key={one.mission.id} entry={one} picked={picked} onOpen={actions.onMission} />)}
      {model.work.length > 0 ? <RailWork sessions={model.work} picked={picked.session !== null && model.work.some((one) => one.pane === picked.session)} onOpen={onUnfold} /> : null}
    </nav>
  );
}

/**
 * 볼 것 as one line (operator decisions 2026-12-10, 2026-12-12): the files mark and the View count beside it (`N+` while
 * the list holds more than it counts), the 볼 것 dot on the mark's corner while any View is not looked at, `볼 것 N` in its
 * hint, and a press unfolding the column, whose 볼 것 head shows them all where the list has that page (2026-12-13); the
 * bot room's folded 파일 explorer draws its 볼 것 the same way (`FilesRail`, operator 2026-12-20).
 */
export function RailViews({ views, picked, onOpen }: { views: Pick<ListViews, "total" | "more" | "unseen">; picked: boolean; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const unseen = views.unseen;
  const count = views.more ? `${views.total}+` : `${views.total}`;
  const label = [`${t("desk.opened.views")} ${count}`, unseen ? t("desk.outputs.unseen") : null].filter(Boolean).join(" · ");
  return (
    <RailItem label={label} picked={picked} onClick={onOpen} dot={unseen ? <UnseenMark /> : null} number={count} data-thread-list-rail-views={views.total}>
      <FilesIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />
    </RailItem>
  );
}

/** A mission as one line: its mark, its progress beside it as its chip counts it (`missionCounts`), its most urgent session's dot. */
function RailMission({ entry, picked, onOpen }: { entry: ListMission; picked: ListPicked; onOpen: (mission: string) => void }) {
  const { mission, sessions } = entry;
  const { done, total } = missionCounts(mission);
  const number = missionNumber(mission.id);
  const urgent = urgentSessions(sessions)[0] ?? null;
  const shown = picked.line === pickKey.mission(mission.id) || sessions.some((one) => one.pane === picked.session);
  return (
    <RailItem label={[`${number ? `${number} · ` : ""}${mission.title} · ${done}/${total}`, urgent?.mark ? urgent.words : null].filter(Boolean).join(" · ")} picked={shown} onClick={() => onOpen(mission.id)} dot={sessionDot(urgent)} number={`${done}/${total}`} data-thread-list-rail-mission={mission.id} data-thread-list-rail-mark={urgent?.mark ?? "none"}>
      <KindIcon kind="mission" className="size-(--size-icon)" />
    </RailItem>
  );
}

/**
 * 작업's sessions as one line (operator, 2026-12-12, mission-148 mockup v2): the marks of the agent kinds its most urgent
 * sessions run, two overlapped at most with the most urgent in front, their count as the group's head counts them, and the most urgent one's dot;
 * dimmed only once every one of them ended. A press unfolds the column, where each has its line.
 */
function RailWork({ sessions, picked, onOpen }: { sessions: ListSession[]; picked: boolean; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const ranked = urgentSessions(sessions);
  const urgent = ranked[0]!;
  const kinds = [...new Set(ranked.map((one) => one.agent))].slice(0, WORK_MARKS);
  return (
    <RailItem
      label={[`${t("desk.opened.work")} ${sessions.length}`, urgent.words].filter(Boolean).join(" · ")}
      picked={picked}
      className={cn(sessions.every((one) => one.ended) && "opacity-(--opacity-dimmed)")}
      onClick={onOpen}
      dot={sessionDot(urgent)}
      number={`${sessions.length}`}
      data-thread-list-rail-work={sessions.length}
      data-thread-list-rail-mark={urgent.mark ?? "none"}
    >
      <span className="flex [&>*]:relative [&>*+*]:-ml-sm [&>*:first-child]:z-10" data-thread-list-rail-agents={kinds.map((kind) => kind ?? "shell").join(" ")}>
        {kinds.map((kind) => <SessionMark key={kind ?? "shell"} agent={kind} />)}
      </span>
    </RailItem>
  );
}

/** The dot a session's row draws, for the line that stands for it. */
function sessionDot(session: ListSession | null): ReactNode {
  return session?.mark ? <StatusMark mark={session.mark} read={session.read} /> : null;
}

/** A session's mark where its name is not drawn: its agent's logo, or the shell's mark for a pane with no agent. */
export function SessionMark({ agent }: { agent: string | null | undefined }) {
  return agent ? <AgentMark kind={agent} /> : <TerminalSquareIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />;
}

/**
 * One line of the rail, centred in it: its mark, its `dot` on the mark's corner (`MarkWithCornerDot`), its `number`
 * beside it in mono figures at the micro size, and the group's words as its name and hint.
 */
function RailItem({ label, picked = false, className, onClick, dot = null, number, children, ...data }: { label: string; picked?: boolean; className?: string; onClick: () => void; dot?: ReactNode; number: string; children: ReactNode } & { [mark: `data-${string}`]: string | undefined }) {
  return (
    <Hint label={label} side="right">
      <RowButton className={cn("h-(--size-sidebar-line) justify-center gap-xxs rounded-sm px-none py-none", picked && PICKED, className)} aria-current={picked ? "true" : undefined} aria-label={label} onClick={onClick} {...data}>
        <MarkWithCornerDot dot={dot}>{children}</MarkWithCornerDot>
        <span className="min-w-0 truncate font-mono text-micro tabular-nums text-muted-foreground" data-thread-list-rail-number={number}>{number}</span>
      </RowButton>
    </Hint>
  );
}
