// A Hide Bot thread's list folded to its icon rail (operator decisions 2026-12-10, thread80 mockup ③, and 2026-12-12,
// mission-148 mockup section 1): what the list's 볼 것, mission and session lines draw, cut to one rule: the line's mark
// in one icon column, its number beside it, its state's dot on the mark's corner, as the device rail's tile wears its
// mark, and its words in a hint. It decides nothing about a state: an item draws the mark its line carries, the 볼 것 dot
// while a View is not looked at and the dot a session's row draws.

import type { ReactNode } from "react";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionCounts, missionNumber } from "../../missions";
import { pickKey, type ListMission, type ListSession, type ThreadListModel } from "../../threadList";
import { FilesIcon, TerminalSquareIcon } from "lucide-react";
import { MarkWithCornerDot } from "../bot-mark";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { UnseenMark } from "./desk-job-card";
import { PICKED, type ListActions, type ListPicked, type ListViews } from "./thread-list";

/**
 * The rail: 볼 것 as one item with its count and one 볼 것 dot while any View is not looked at, then each mission as the
 * mission mark and its progress, and its sessions, then 작업's sessions, each session its agent's mark wearing the state
 * dot its row draws, dimmed once ended; the groups stand apart by spacing alone. A press opens what the line opens and
 * the session or the mission map the left shows reads as picked. PR, 브라우저 and 파일 have no item: they wait for the
 * column to unfold.
 */
export function ThreadListRail({ model, views, picked, actions, onUnfold, label }: { model: ThreadListModel; views: ListViews | null; picked: ListPicked; actions: Pick<ListActions, "onMission" | "onSession">; /** 볼 것's item where the list has no page of them all: the column unfolds. */ onUnfold?: () => void; /** Its name for a reader, a thread's by default. */ label?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={label ?? t("desk.opened.label")} className="flex min-h-0 min-w-0 flex-1 flex-col gap-sm overflow-y-auto px-xxs py-sm" data-thread-list-rail={model.count}>
      {views && (views.onAll ?? onUnfold) ? (
        <section className="flex flex-col" data-thread-list-group="views">
          <RailViews views={views} picked={picked.views} onOpen={(views.onAll ?? onUnfold)!} />
        </section>
      ) : null}
      {model.missions.length > 0 ? (
        <section className="flex flex-col" data-thread-list-group="missions">
          {model.missions.map((one) => <RailMission key={one.mission.id} entry={one} picked={picked} actions={actions} />)}
        </section>
      ) : null}
      {model.work.length > 0 ? (
        <section className="flex flex-col" data-thread-list-group="work">
          {model.work.map((session) => <RailSession key={session.pane} session={session} picked={picked.session === session.pane} onOpen={actions.onSession} />)}
        </section>
      ) : null}
    </nav>
  );
}

/**
 * 볼 것 as one item (operator decisions 2026-12-10, 2026-12-12): the files mark and the View count beside it (`N+` while
 * the list holds more than it counts), the 볼 것 dot on the mark's corner while any View is not looked at, `볼 것 N` in its
 * hint, and a press showing them all in the content as the group's head does.
 */
function RailViews({ views, picked, onOpen }: { views: ListViews; picked: boolean; onOpen: () => void }) {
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

/** A mission as its mark and its progress beside it, `done/total` as its chip counts it (`missionCounts`). */
function RailMission({ entry, picked, actions }: { entry: ListMission; picked: ListPicked; actions: Pick<ListActions, "onMission" | "onSession"> }) {
  const { mission, sessions } = entry;
  const { done, total } = missionCounts(mission);
  const number = missionNumber(mission.id);
  return (
    <>
      <RailItem label={`${number ? `${number} · ` : ""}${mission.title} · ${done}/${total}`} picked={picked.line === pickKey.mission(mission.id)} onClick={() => actions.onMission(mission.id)} number={`${done}/${total}`} data-thread-list-rail-mission={mission.id}>
        <KindIcon kind="mission" className="size-(--size-icon)" />
      </RailItem>
      {sessions.map((session) => <RailSession key={session.pane} session={session} picked={picked.session === session.pane} onOpen={actions.onSession} />)}
    </>
  );
}

/** A session as its agent's mark, or a shell's, wearing its row's state dot on the corner; dimmed once ended. */
function RailSession({ session, picked, onOpen }: { session: ListSession; picked: boolean; onOpen: (pane: string) => void }) {
  return (
    <RailItem
      label={[session.name, session.words].filter(Boolean).join(" · ")}
      picked={picked}
      className={cn(session.ended && "opacity-(--opacity-dimmed)")}
      onClick={() => onOpen(session.pane)}
      dot={session.mark ? <StatusMark mark={session.mark} read={session.read} /> : null}
      data-thread-list-rail-session={session.pane}
      data-thread-list-rail-mark={session.mark ?? "none"}
    >
      <SessionMark agent={session.agent} />
    </RailItem>
  );
}

/** A session's mark where its name is not drawn: its agent's logo, or the shell's mark for a pane with no agent. */
export function SessionMark({ agent }: { agent: string | null | undefined }) {
  return agent ? <AgentMark kind={agent} /> : <TerminalSquareIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />;
}

/**
 * One item of the rail: its mark in the rail's one icon column, left-aligned, its `dot` on the mark's corner
 * (`MarkWithCornerDot`), its `number` beside it in mono figures at the micro size, which a 48 px rail holds `1/3` in beside the mark, and the row's words as its name and hint.
 */
function RailItem({ label, picked = false, className, onClick, dot = null, number = null, children, ...data }: { label: string; picked?: boolean; className?: string; onClick: () => void; dot?: ReactNode; number?: string | null; children: ReactNode } & { [mark: `data-${string}`]: string | undefined }) {
  return (
    <Hint label={label} side="right">
      <RowButton className={cn("h-(--size-sidebar-line) gap-xxs rounded-sm py-none pr-none pl-xs", picked && PICKED, className)} aria-current={picked ? "true" : undefined} aria-label={label} onClick={onClick} {...data}>
        <span className="flex w-(--size-agent-badge-compact) shrink-0 justify-center" data-thread-list-rail-icon="true">
          <MarkWithCornerDot dot={dot}>{children}</MarkWithCornerDot>
        </span>
        {number !== null ? <span className="min-w-0 truncate font-mono text-micro tabular-nums text-muted-foreground" data-thread-list-rail-number={number}>{number}</span> : null}
      </RowButton>
    </Hint>
  );
}
