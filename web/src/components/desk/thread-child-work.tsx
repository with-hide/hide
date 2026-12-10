// The lines under a Hide Bot thread's reply bar (operator decision 2026-12-10, mockup child-working-9 B): while its
// missions or the sessions it started work or wait on the operator, `↳` a line for its mission, then one for its
// sessions, whatever its bot does; nothing at all once none does. Its reply bar's own dot keeps its rule, so what moves
// is here: a mission's cells at work and the sessions line's dot and name. What waits on the operator stands still in
// the warning colour, and a reduced-motion setting stills both (`motion-safe`, `.working-shimmer`).

import { useState } from "react";
import type { Actions } from "../../actions";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionCells, missionCounts, type CellTone } from "../../missions";
import { MissionHover } from "../../PaneMissionChip";
import type { DeskThreadChildSession, DeskThreadChildWork, Mission } from "../../snapshot";
import { useShellStore } from "../../store";
import { childHold, childMissionLine, childSessionsLine } from "../../threadChildWork";
import { KindIcon } from "../kind-mark";
import { ProgressCells, TONE_FILL } from "../mission-tone";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "../ui/popover";
import { RowButton } from "../ui/row-button";

/** Where the lines' presses go, as a press on the same thing inside the thread goes. */
export type ChildWorkActions = {
  /** A session: its pane, with the keyboard in its box while it asks (`DeskStartLine`'s `onAnswer`, else `onOpen`). */
  onSession: (pane: string, answer: boolean) => void;
  /** The app's actions as Desk's parts call them, whose `openMission` opens a mission's map on Desk's desk. */
  parts: Actions;
};

/** One line under the bar: the reply bar's caption, starting under its dot. */
const LINE = "pointer-events-none relative flex h-(--size-sidebar-line) min-w-0 items-center gap-xs";

/** A mission's cells as every chip colours them, the ones at work breathing while it moves. */
const BREATHING: Record<CellTone, string> = { ...TONE_FILL, working: cn(TONE_FILL.working, "motion-safe:animate-working-pulse") };

/**
 * The lines of a thread's row: its first mission's, then its sessions', each only while it has one; `asking` is the
 * row's missions that ask the operator now (`asking_missions`).
 */
export function ThreadChildWork({ work, asking, onThread, actions }: { work: DeskThreadChildWork; asking: readonly string[]; onThread: () => void; actions: ChildWorkActions }) {
  const [mission] = work.missions ?? [];
  const sessions = work.sessions ?? [];
  return (
    <>
      {mission ? <StoredMissionLine id={mission} asks={asking.includes(mission)} onThread={onThread} actions={actions} /> : null}
      {sessions.length > 0 ? <SessionsLine sessions={sessions} onSession={actions.onSession} /> : null}
    </>
  );
}

/** A mission's line, while the window's store holds the mission: its record draws it, as every chip of it is drawn. */
function StoredMissionLine({ id, asks, onThread, actions }: { id: string; asks: boolean; onThread: () => void; actions: ChildWorkActions }) {
  const mission = useShellStore((s) => s.rest?.missions?.items.find((one) => one.id === id) ?? null);
  return mission ? <MissionLine mission={mission} asks={asks} onThread={onThread} actions={actions} /> : null;
}

/**
 * `↳ [◇ 미션 제목] ▮▮▯▯ 2/6 화면 구현 외 1`: the mission's chip (its kind's mark and its title), which shows its hover
 * card with the steps at work and opens its map as the Conductor pane's chip does; its cells and counts; and what it
 * does now (`childMissionLine`). Waiting on the operator, the chip and its to-do take the warning colour and the to-do
 * opens the thread, where its question card takes the answer.
 */
function MissionLine({ mission, asks, onThread, actions }: { mission: Mission; asks: boolean; onThread: () => void; actions: ChildWorkActions }) {
  const { t } = useInterfaceTranslation();
  const line = childMissionLine(mission, asks, t);
  const { done, total } = missionCounts(mission);
  const cells = missionCells(mission);
  return (
    <div className={LINE} data-desk-thread-child="mission" data-desk-thread-child-mission={mission.id} data-desk-thread-child-turn={line.turn ? "true" : undefined} data-desk-thread-child-moving={line.moving ? "true" : undefined}>
      <Arrow />
      <MissionHover paneId={mission.conductor.pane_id} mission={mission} actions={actions.parts}>
        {(anchor) => (
          <Button
            variant="text"
            size="inline"
            {...anchor}
            className={cn("pointer-events-auto h-(--size-sidebar-line-detail) min-w-0 max-w-(--size-mission-card-min) shrink gap-xxs rounded-sm border px-xs text-caption font-normal hover:fill-hovered", line.turn ? "border-warning text-warning hover:text-warning" : "border-border text-foreground hover:text-foreground")}
            data-desk-thread-child-chip={mission.id}
          >
            <KindIcon kind="mission" className="size-(--size-icon-sm)" />
            <span className="min-w-0 truncate">{mission.title}</span>
          </Button>
        )}
      </MissionHover>
      {cells.length > 0 ? <ProgressCells tones={cells} fill={line.moving ? BREATHING : undefined} size="track" /> : null}
      {total > 0 ? <span className="shrink-0 font-mono tabular-nums text-subtle-foreground" data-desk-thread-child-counts={`${done}/${total}`}>{done}/{total}</span> : null}
      {line.words === null ? null : line.turn ? (
        <Button variant="text-link" size="inline" className="pointer-events-auto min-w-0 truncate text-caption text-warning" onClick={onThread} data-desk-thread-child-todo="true">{line.words}</Button>
      ) : <span className="min-w-0 truncate text-subtle-foreground" data-desk-thread-child-words="true">{line.words}</span>}
    </div>
  );
}

/**
 * `↳ ● [logos] 화면 구현 외 2개`: the session it names (the one waiting on the operator, else the newest at work), the
 * dot breathing and the name shimmering while it works; waiting, still, with what it waits for in the warning colour
 * (`· 승인 기다림`). A press on its name or logos opens it as its line in the thread does; `외 n개` lists them all.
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
      <Arrow />
      {hold ? null : <StatusMark mark="going" data-desk-thread-child-dot="true" />}
      <Button
        variant="text"
        size="inline"
        disabled={pane === null}
        aria-label={t("desk.list.child.open", { name: named.title })}
        className="pointer-events-auto h-auto min-w-0 shrink gap-xs text-caption font-normal disabled:opacity-100"
        onClick={pane === null ? undefined : () => onSession(pane, named.ask !== undefined)}
        data-desk-thread-child-session={pane ?? named.job}
      >
        <LogoStack kinds={logos} />
        <span className={cn("min-w-0 truncate", hold ? "text-subtle-foreground" : "working-shimmer")} data-desk-thread-child-name="true">{named.title}</span>
      </Button>
      {hold ? <span className="shrink-0 text-warning" data-desk-thread-child-hold={named.ask ?? "limit"}>· {t(hold)}</span> : null}
      {rest.length > 0 ? <AllSessions sessions={sessions} more={rest.length} onSession={onSession} /> : null}
    </div>
  );
}

function Arrow() {
  return <span aria-hidden="true" className="shrink-0 text-muted-foreground">↳</span>;
}

/**
 * The agents' logos laid over one another, the first in front, each ringed in the page's ground to stand apart: drawn
 * last to first, right to left, so the first is painted over the rest.
 */
function LogoStack({ kinds }: { kinds: readonly string[] }) {
  const back = [...kinds].reverse();
  return (
    <span className="flex shrink-0 flex-row-reverse items-center" data-desk-thread-child-logos={kinds.join(" ")}>
      {back.map((kind, index) => (
        <span key={index} className={cn("flex rounded-xs bg-background ring-2 ring-background", index < back.length - 1 && "-ml-xs")}>
          <AgentMark kind={kind} />
        </span>
      ))}
    </span>
  );
}

/** `외 n개`: the sessions at work in a list, each as the thread's own list draws it, a press opening it. */
function AllSessions({ sessions, more, onSession }: { sessions: readonly DeskThreadChildSession[]; more: number; onSession: ChildWorkActions["onSession"] }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="text-link" size="inline" aria-label={t("desk.list.child.more", { count: more })} className="pointer-events-auto shrink-0 text-caption text-muted-foreground" data-desk-thread-child-more={more}>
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
