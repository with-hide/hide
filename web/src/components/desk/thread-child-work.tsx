// The lines under a Hide Bot thread's line in its bot's conversation (operator decisions 2026-12-10, mockups child-working-9 B
// and child-working-10): while its missions or the sessions it started work or wait on the operator, a line for its mission,
// then one for its sessions, whatever its bot does; nothing at all once none does. They hang from the thread's title on the agent
// tree's corner, one text step under it and in its muted grey, so the title stays the line's own and they read as its work
// (operator 2026-12-22). Its own dot keeps its rule, so what moves is here: a mission's part at work and the sessions line's
// dot and name. What waits on the operator stands still in the warning colour, and a reduced-motion setting stills both
// (`motion-safe`, `.working-shimmer`).

import { useState } from "react";
import type { Actions } from "../../actions";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { MissionHover } from "../../PaneMissionChip";
import type { DeskThreadChildSession, DeskThreadChildWork, DeskThreadRow, Mission, SessionPull } from "../../snapshot";
import { useShellStore } from "../../store";
import type { LineAsk } from "../../talkLines";
import { childHold, childMissionLine, childProgress, childSessionsLine, type ChildMissionLine } from "../../threadChildWork";
import { RAIL_ELBOW } from "../agent-tree";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "../ui/popover";
import { RowButton } from "../ui/row-button";

/** Where one thread's lines' presses go, as a press on the same thing inside that thread goes. */
export type ChildWorkActions = {
  /** A session: its pane, with the keyboard in its box while it asks (`DeskStartLine`'s `onAnswer`, else `onOpen`). */
  onSession: (pane: string, answer: boolean) => void;
  /** The app's actions as Desk's parts call them, whose `openMission` opens a mission's map on Desk's desk. */
  parts: Actions;
};

/** Where a room's reply bars read their pull requests and what a press on one opens; null where no bar draws them. */
export type RowPulls = {
  /** The pull requests of a thread's sessions and their descendants, the core's (`made.pulls`, the phone's as it holds them). */
  of: (row: DeskThreadRow) => readonly SessionPull[];
  /** A press on one on `thread`'s bar, which opens it for that thread as its lines open what they name. */
  onOpen: (pull: SessionPull, thread: number) => void;
};

/**
 * What the lines hang from, the last thing before the title (`ThreadFace`): its agent's logo or, where none is drawn, its
 * status mark. The lines start where the title starts, and the branch comes down from that thing's middle.
 */
const FROM = {
  logo: { words: "pl-[calc(var(--size-agent-mark)+var(--size-agent-badge-compact)+(var(--spacing-xs)+var(--spacing-xxs))*2)]", rail: "left-[calc(var(--size-agent-mark)+var(--spacing-xs)+var(--spacing-xxs)+var(--size-agent-badge-compact)/2)]", reach: "w-[calc(var(--size-agent-badge-compact)/2+var(--spacing-xs))]" },
  mark: { words: "pl-[calc(var(--size-agent-mark)+var(--spacing-xs)+var(--spacing-xxs))]", rail: "left-[calc(var(--size-agent-mark)/2)]", reach: "w-[calc(var(--size-agent-mark)/2+var(--spacing-xs))]" },
} as const;

/** One line under the bar: a step under its words and as tall as they are, so the thread's line keeps its height when one takes the other's place. */
const LINE = "pointer-events-none relative flex h-[calc(var(--text-caption)*1.5)] min-w-0 items-center gap-xs text-micro text-muted-foreground";
/** From the title's foot, past any words under it, to the middle of the last line. */
const RAIL = "pointer-events-none absolute top-(--size-icon-lg) bottom-[calc(var(--text-caption)*0.75)] opacity-(--opacity-secondary)";

/** What of a row's work has a line to draw: its first mission, once the window's store holds its record, and its sessions. */
type StandingWork = { mission: Mission | null; sessions: readonly DeskThreadChildSession[] };

/** The lines that stand under a row now; null while none does, and its own words then stand. */
export function useStandingWork(work: DeskThreadChildWork | undefined): StandingWork | null {
  const first = work?.missions?.[0];
  const mission = useShellStore((s) => (first === undefined ? null : (s.rest?.missions?.items.find((one) => one.id === first) ?? null)));
  const sessions = work?.sessions ?? NO_SESSIONS;
  return mission || sessions.length > 0 ? { mission, sessions } : null;
}

const NO_SESSIONS: readonly DeskThreadChildSession[] = [];

/** Whether the question `ask`, once read, is what one of the lines that stand says in the warning colour, so the line over them does not say it twice. */
export function askSaidBelow(ask: LineAsk | null, row: Pick<DeskThreadRow, "asking_missions">, work: StandingWork): boolean {
  if (ask?.ask.kind === "mission") return work.mission?.id === ask.ask.mission && row.asking_missions?.includes(ask.ask.mission) === true;
  // The core marks `ask` on the one session its thread's question is about.
  return ask?.ask.kind === "session" && work.sessions.some((session) => session.ask !== undefined);
}

/**
 * The lines of a thread's row: its first mission's, then its sessions', each only while it has one; `asking` is the
 * row's missions that ask the operator now (`asking_missions`). Its branch is laid out in the line's own frame (`LineFrame`).
 */
export function ThreadChildWork({ work: { mission, sessions }, asking, onThread, actions, from }: { work: StandingWork; asking: readonly string[]; onThread: () => void; actions: ChildWorkActions; /** Null under the operator's bubble, where the line stands at the right with no title to hang from (`ThreadFace` `mine`). */ from: keyof typeof FROM | null }) {
  const place = from === null ? null : FROM[from];
  return (
    <div className={cn("flex min-w-0 flex-col", place?.words ?? "items-end")} data-desk-thread-children="true">
      {place ? <span aria-hidden="true" className={cn(RAIL, place.rail, place.reach, RAIL_ELBOW)} data-desk-thread-child-branch="true" /> : null}
      {mission ? (
        <div className="relative flex min-w-0">
          {place && sessions.length > 0 ? <span aria-hidden="true" className={cn("absolute top-1/2 right-full mr-xxs h-(--size-hairline) bg-lineage-rail opacity-(--opacity-secondary)", place.reach)} /> : null}
          <MissionLine mission={mission} asks={asking.includes(mission.id)} onThread={onThread} actions={actions} />
        </div>
      ) : null}
      {sessions.length > 0 ? <SessionsLine sessions={sessions} onSession={actions.onSession} /> : null}
    </div>
  );
}

/**
 * `◇ 미션 제목 ▬▭▭ 3/9 이슈 수정 외 2개`: the mission's mark and title, which show its hover card with the steps at work and
 * open its map as the Conductor pane's chip does; its thin bar and counts; and what it does now (`childMissionLine`).
 * Waiting on the operator, the bar's done part and the to-do take the warning colour and the to-do opens the thread,
 * whose question card takes the answer; waiting on its merges, the bar is full and it says `· 머지 대기`.
 */
function MissionLine({ mission, asks, onThread, actions }: { mission: Mission; asks: boolean; onThread: () => void; actions: ChildWorkActions }) {
  const { t } = useInterfaceTranslation();
  const line = childMissionLine(mission, asks, t);
  const progress = childProgress(mission, line.state);
  return (
    <div className={LINE} data-desk-thread-child="mission" data-desk-thread-child-mission={mission.id} data-desk-thread-child-state={line.state} data-desk-thread-child-moving={line.moving ? "true" : undefined}>
      <MissionHover paneId={mission.conductor.pane_id} mission={mission} actions={actions.parts}>
        {(anchor) => (
          <Button variant="text" size="inline" {...anchor} className="pointer-events-auto min-w-0 max-w-(--size-mission-card-min) shrink gap-xxs text-micro font-normal text-subtle-foreground hover:text-foreground" data-desk-thread-child-chip={mission.id}>
            <KindIcon kind="mission" className="size-(--size-icon-sm)" />
            <span className="min-w-0 truncate">{mission.title}</span>
          </Button>
        )}
      </MissionHover>
      {progress.total > 0 ? <ChildProgress {...progress} turn={line.state === "turn"} moving={line.moving} /> : null}
      {progress.total > 0 ? <span className="shrink-0 font-mono tabular-nums" data-desk-thread-child-counts={`${progress.done}/${progress.total}`}>{progress.done}/{progress.total}</span> : null}
      <MissionWords line={line} onThread={onThread} />
    </div>
  );
}

/** What the mission does now: the step at work and `외 n개`, or after a dot its to-do, `머지 대기` or `계획 중`. */
function MissionWords({ line, onThread }: { line: ChildMissionLine; onThread: () => void }) {
  const { t } = useInterfaceTranslation();
  if (line.words === null) return null;
  if (line.state === "turn") {
    return <Button variant="text-link" size="inline" className="pointer-events-auto min-w-0 truncate text-micro text-warning" onClick={onThread} data-desk-thread-child-todo="true">· {line.words}</Button>;
  }
  if (line.state !== "work") return <span className="min-w-0 truncate" data-desk-thread-child-words="true">· {line.words}</span>;
  return (
    <>
      <span className={cn("min-w-0 truncate", line.moving ? "working-shimmer" : "text-subtle-foreground")} data-desk-thread-child-words="true">{line.words}</span>
      {line.more > 0 ? <span className="shrink-0">{t("desk.running.more", { count: line.more })}</span> : null}
    </>
  );
}

/** The mission's bar: the part done, then the part at work breathing while it moves; done in the warning colour while it asks. */
function ChildProgress({ done, working, total, turn, moving }: { done: number; working: number; total: number; turn: boolean; moving: boolean }) {
  const part = (count: number) => `${(count / total) * 100}%`;
  return (
    <span aria-hidden="true" className="relative h-(--size-child-progress-h) w-(--size-child-progress) shrink-0 overflow-hidden rounded-full bg-muted" data-desk-thread-child-progress={`${done} ${working} ${total}`}>
      <span className={cn("absolute inset-y-0 left-0 rounded-full", turn ? "bg-warning" : "bg-subtle-foreground")} style={{ width: part(done) }} />
      {working > 0 ? <span className={cn("absolute inset-y-0 rounded-full bg-foreground", moving && "motion-safe:animate-working-pulse")} style={{ left: part(done), width: part(working) }} /> : null}
    </span>
  );
}

/**
 * `● [logos] 화면 구현 외 2개`: the session it names (the one its thread calls the operator about, else the newest at
 * work), the dot breathing and the name shimmering while it works; called, still, with what it waits for in the warning
 * colour (`· 승인 기다림`). A press on its name or logos opens it as its line in the thread does; `외 n개` lists them all.
 */
function SessionsLine({ sessions, onSession }: { sessions: readonly DeskThreadChildSession[]; onSession: ChildWorkActions["onSession"] }) {
  const { t } = useInterfaceTranslation();
  const line = childSessionsLine(sessions);
  if (!line) return null;
  const { named, logos, rest } = line;
  const hold = childHold(named);
  const pane = named.pane_id;
  return (
    <div className={LINE} data-desk-thread-child="sessions" data-desk-thread-child-count={sessions.length} data-desk-thread-child-held={hold ? "true" : undefined}>
      {hold ? null : <StatusMark mark="going" data-desk-thread-child-dot="true" />}
      <Button
        variant="text"
        size="inline"
        disabled={pane === null}
        aria-label={t("desk.list.child.open", { name: named.title })}
        className="pointer-events-auto h-auto min-w-0 shrink gap-xs text-micro font-normal disabled:opacity-100"
        onClick={pane === null ? undefined : () => onSession(pane, named.ask !== undefined)}
        data-desk-thread-child-session={pane ?? named.job}
      >
        <LogoStack kinds={logos} />
        <span className={cn("min-w-0 truncate", hold ? "text-subtle-foreground" : "working-shimmer")} data-desk-thread-child-name="true">{named.title}</span>
      </Button>
      {hold ? <span className="shrink-0 text-warning" data-desk-thread-child-hold={named.ask}>· {t(hold)}</span> : null}
      {rest.length > 0 ? <AllSessions sessions={sessions} more={rest.length} onSession={onSession} /> : null}
    </div>
  );
}

/**
 * The agents' logos at the line's size laid over one another, the first in front: each after it starts under the one
 * before and is cut where that one stands and a sliver after it (`logo-under`), so the row's ground shows between them.
 */
function LogoStack({ kinds }: { kinds: readonly string[] }) {
  return (
    <span className="flex shrink-0 items-center" data-desk-thread-child-logos={kinds.join(" ")}>
      {kinds.map((kind, index) => (
        <span key={index} className={cn("flex", index > 0 && "-ml-xxs logo-under")}>
          <AgentMark kind={kind} className="size-(--size-icon-sm)!" />
        </span>
      ))}
    </span>
  );
}

/** `외 n개`: the sessions in a list, each as the thread's own list draws it, a press opening it. */
function AllSessions({ sessions, more, onSession }: { sessions: readonly DeskThreadChildSession[]; more: number; onSession: ChildWorkActions["onSession"] }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="text-link" size="inline" aria-label={t("desk.list.child.more", { count: more })} className="pointer-events-auto shrink-0 text-micro text-muted-foreground" data-desk-thread-child-more={more}>
          {t("desk.running.more", { count: more })}
        </Button>
      </PopoverTrigger>
      <PopoverContent side="bottom" align="start" collisionPadding={8} className="w-(--size-pr-popover) p-xxs text-caption" data-desk-thread-child-list={sessions.length}>
        {sessions.map((session) => {
          const hold = childHold(session);
          const pane = session.pane_id;
          return (
            <RowButton
              key={session.job}
              disabled={pane === null}
              className="flex min-w-0 items-center gap-xs rounded-sm px-xs py-xs"
              onClick={pane === null ? undefined : () => {
                setOpen(false);
                onSession(pane, session.ask !== undefined);
              }}
              data-desk-thread-child-row={pane ?? session.job}
            >
              <span className="flex w-(--size-icon) shrink-0 justify-center"><StatusMark mark={session.mark} /></span>
              <AgentMark kind={session.agent_kind} />
              <span className="min-w-0 flex-1 truncate text-foreground">{session.title}</span>
              {hold ? <span className="shrink-0 text-warning">{t(hold)}</span> : null}
            </RowButton>
          );
        })}
      </PopoverContent>
    </Popover>
  );
}
