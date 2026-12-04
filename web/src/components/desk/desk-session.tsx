import { ArrowUpRightIcon, EllipsisIcon, FolderIcon, MoonIcon, SquareTerminalIcon, WaypointsIcon } from "lucide-react";
import { useMemo, useRef, type ComponentProps, type ReactNode } from "react";
import type { Actions } from "../../actions";
import type { DeskJob, DeskOutput, DeskPullRequest } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionNumber, missionWorkedIn } from "../../missions";
import { PaneHeadChildren } from "../../PaneHeaderBand";
import { PaneMissionCard, PaneWorkChip, usePaneMission } from "../../PaneMissionChip";
import { PanePlanChip } from "../../PanePlanChip";
import { planOfPane } from "../../plans";
import { useShellStore } from "../../store";
import { DeviceChip } from "../device-chip";
import { Elapsed } from "../elapsed";
import { AncestorPath, usePaneMenu } from "../../PaneRelations";
import { useNoticeFloor } from "../../noticeFloor";
import type { AgentRow, PaneRow, SessionPull } from "../../snapshot";
import { rowPulls } from "../../prMark";
import { ShelfChips } from "./output-shelf";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { PrMark } from "../pr-mark";
import { Hint } from "../ui/tooltip";
import { AskCardView } from "../../mobile/AskCard";
import { JobLead } from "./desk-job-card";
import { AgentMark } from "../../AgentMark";
import { StatusMark } from "../status-mark";

/** What both heads of a Desk session hold to work on it: its pane and the panel's tools. */
type SessionTools = {
  paneId: string;
  /** The session's work name, kept by the panel when its row and card are gone. */
  title: string;
  pane: PaneRow | null;
  sleeping: boolean;
  explorerOpen: boolean;
  /** The panel shows the session's terminal in place of its conversation (`터미널 ⌘J`). */
  terminalOpen?: boolean;
  filesChord: string | null;
  terminalChord: string | null;
  /** The app's actions with Desk's own opens: a mission, a PR or a session opens beside Desk. */
  deskActions: Actions;
  onFiles: () => void;
  onTerminal: () => void;
  /** ↗, `원래 화면에서 보기` in its hint (feedback 1 D2): the session's own tab, its terminal with the sidebar and files, as a sidebar row's ⌘-click (Ctrl on Windows and Linux) opens it; Desk leaves the front. */
  onOwnTab: () => void;
};

/**
 * The session panel's head (PRD desk-2-ui D-09, D-10, D-21, B6, B9, B43,
 * B47; Doop H 다 and H2 1, operator decision 2026-11-25). One line is the
 * session as the pane head draws it: its status, its agent, its ancestors
 * (each opening that session beside Desk), its work name as the sidebar row
 * names it, then its tools (`SessionHeadTools`); `‹ 한눈에` above
 * it closes it (`GlanceCrumb`), so it has no `✕` of its own. A quiet
 * second line stands only when there is something to know: the machine when
 * it is another device (this machine is never named), a device that is not
 * connected, the mission it conducts as the app's mission chip and its name,
 * or the one it works a node of by its number and name, and its plan as the
 * pane's plan chip. What it made and its PRs are on the shelf below.
 *
 * A session whose pane is gone, opened from its record (`ended`, feedback 2,
 * frame K), reads `끝남` after its title and keeps nothing more: it has no pane,
 * terminal, files or menu; its second line names its machine and its pull
 * requests, which no shelf lists for it.
 */
export function SessionHead({ job, row, machine, disconnected, ended = null, ...tools }: SessionTools & {
  /** The core's card of the session, absent before it arrives and once its row is gone (PRD desk-2-ui B6, B43). */
  job: DeskJob | null;
  row: AgentRow | null;
  /** The machine's name when the session runs on another device; null on this machine. */
  machine: string | null;
  disconnected: boolean;
  /** The pull requests of a session opened from its record, its pane gone; null for a session with a pane. */
  ended?: { pulls: readonly DeskPullRequest[] } | null;
}) {
  const { t } = useInterfaceTranslation();
  const { paneId, title, pane, sleeping, deskActions } = tools;
  const conducts = usePaneMission(paneId);
  // The record is picked from the store and the pair made from it here: a selector making a new pair on each read
  // would never settle.
  const rest = useShellStore((s) => s.rest);
  const agentId = job?.agent_id ?? null;
  const works = useMemo(() => (row && !conducts ? missionWorkedIn(rest, row, agentId) : null), [rest, row, conducts, agentId]);
  const plan = useShellStore((s) => (sleeping ? null : planOfPane(s.rest, paneId)));
  const lead = job ? <JobLead job={job} /> : row ? <><StatusMark mark={row.mark} /><AgentMark kind={row.agent_kind} /></> : null;
  const pulls = ended?.pulls ?? [];
  const known = machine !== null || disconnected || conducts !== null || works !== null || plan !== null || pulls.length > 0;
  return (
    <header className="flex shrink-0 flex-col gap-xxs border-b border-border px-md py-xs text-caption" data-desk-session-head={ended ? "ended" : sleeping ? "sleeping" : (job?.state ?? "pending")}>
      <div className="flex h-(--size-control-sm) min-w-0 items-center gap-xs">
        {sleeping ? <MoonIcon aria-label={t("desk.job.sleeping")} className="size-(--size-icon-sm) shrink-0 text-muted-foreground" data-desk-session-asleep="true" /> : lead}
        <nav className="flex min-w-0 flex-1 items-center gap-xxs text-subtle-foreground" aria-label={t("desk.thread.path")}>
          {pane ? <AncestorPath pane={pane} actions={deskActions} names="always" /> : null}
          <Hint label={title} reveals>
            <span className="min-w-0 truncate text-body font-semibold text-foreground" aria-current="page" data-desk-session-title="true">{title}</span>
          </Hint>
          {ended ? <span className="ml-xs shrink-0 text-muted-foreground" data-desk-session-ended="true">{t("desk.job.done")}</span> : null}
        </nav>
        {ended ? null : <SessionHeadTools {...tools} />}
      </div>
      {known ? (
        <div className="flex min-w-0 items-center gap-xs pl-(--size-control-sm) text-caption text-muted-foreground" data-desk-session-meta="true">
          {machine ? <DeviceChip label={machine} variant="inline" className="shrink-0" /> : null}
          {disconnected ? <span className="shrink-0 text-warning" data-desk-session-disconnected="true">{t("desk.room.disconnected")}</span> : null}
          {conducts ? (
            <span className="flex min-w-0 items-center" data-desk-session-mission={conducts.id}>
              <PaneMissionCard paneId={paneId} mission={conducts} actions={deskActions} />
            </span>
          ) : null}
          {works ? (
            <Button variant="text" size="inline" className="min-w-0 gap-xxs text-caption text-subtle-foreground" aria-label={t("desk.room.workedMission", { title: works.mission.title })} data-desk-session-mission={works.mission.id} onClick={() => deskActions.openMission(works.mission.id)}>
              <WaypointsIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
              {missionNumber(works.mission.id) ? <span className="shrink-0 font-mono text-micro text-muted-foreground">{missionNumber(works.mission.id)}</span> : null}
              <span className="min-w-0 truncate">{works.mission.title}</span>
            </Button>
          ) : null}
          {plan && !conducts ? <PanePlanChip paneId={paneId} actions={deskActions} /> : null}
          {pulls.map((pull) => <EndedPull key={pull.number} pull={pull} />)}
        </div>
      ) : null}
    </header>
  );
}

/**
 * The head of a Hide Bot thread's session tab (PRD hide-bot-threads B13; Doop page `봇 스레드 위쪽 정리 (12-04)`,
 * frame ⑦): one row of the pane head's own parts in the pane head's order, leaving out what the tab already shows (its
 * status, its agent, its name) and what only a pane has (zoom, close, the conversation toggle, ◧). At its left what the
 * session made, `뷰 N`, the work chip (`PaneWorkChip`: the mission it conducts by its number, cells and count, or its
 * plan) and its pull requests (`ShelfChips`); at its right the machine when it is another device, said in the warning
 * colour while that device is not connected, then its tools (`SessionHeadTools`). The row stands with its tools alone
 * when the session made nothing yet, as a pane head does. A session whose pane is gone, opened from its record (`ended`),
 * keeps its pull requests and `끝남`, with no tools.
 */
export function SessionTabHead({ job, row, machine, disconnected, ended = null, onOutput, onPull, ...tools }: SessionTools & {
  /** The core's card of the session, whose outputs `뷰 N` lists; absent before it arrives and once its row is gone. */
  job: DeskJob | null;
  row: AgentRow | null;
  /** The machine's name when the session runs on another device; null on this machine. */
  machine: string | null;
  disconnected: boolean;
  /** The pull requests of a session opened from its record, its pane gone; null for a session with a pane. */
  ended?: { pulls: readonly DeskPullRequest[] } | null;
  onOutput: (output: DeskOutput) => void;
  /** Opens one of the session's pull requests; `external` (⌘-press) on its host. */
  onPull: (pull: SessionPull, external: boolean) => void;
}) {
  const { t } = useInterfaceTranslation();
  const { paneId, sleeping, deskActions } = tools;
  const pulls = useMemo(() => (row ? rowPulls(row) : []), [row]);
  return (
    <header className="@container/pane flex h-(--size-control-lg) shrink-0 items-center gap-xs overflow-hidden border-b border-border px-md text-caption" data-desk-session-head={ended ? "ended" : sleeping ? "sleeping" : (job?.state ?? "pending")} data-desk-session-tab-head="true">
      <div className="flex min-w-0 flex-1 items-center gap-xs overflow-hidden" data-desk-session-made="true">
        {ended ? (
          <>
            {ended.pulls.map((pull) => <EndedPull key={pull.number} pull={pull} />)}
            <span className="shrink-0 text-muted-foreground" data-desk-session-ended="true">{t("desk.job.done")}</span>
          </>
        ) : (
          <ShelfChips outputs={job?.outputs ?? NO_OUTPUTS} more={job?.outputs_more ?? false} pulls={pulls} row={row} size="head" work={<PaneWorkChip paneId={paneId} actions={deskActions} />} onOpen={onOutput} onPull={onPull} />
        )}
      </div>
      {machine ? <DeviceChip label={disconnected ? `${machine} · ${t("desk.room.disconnected")}` : machine} className={cn("shrink-0", disconnected && "border-warning/60 text-warning")} /> : null}
      {!machine && disconnected ? <span className="shrink-0 text-warning" data-desk-session-disconnected="true">{t("desk.room.disconnected")}</span> : null}
      {ended ? null : <SessionHeadTools {...tools} />}
    </header>
  );
}

const NO_OUTPUTS: readonly DeskOutput[] = [];

/** A pull request of a session opened from its record, as its record keeps it: its number and state. */
function EndedPull({ pull }: { pull: DeskPullRequest }) {
  return (
    <Badge variant="secondary" className="gap-xxs" data-desk-session-pr={pull.number}>
      <PrMark state={pull.state} compact />#{pull.number}
    </Badge>
  );
}

/**
 * The tools at a Desk session head's right: the children chip on a parent, ↗ to its own tab, `파일` and `터미널` as
 * icons (the terminal hidden while it sleeps, and drawn pressed while the panel shows it in place of the conversation)
 * and the pane's menu. Desk's head has no turn row under it, so it holds the children chip in every turn row mode.
 */
function SessionHeadTools({ paneId, title, pane, sleeping, explorerOpen, terminalOpen = false, filesChord, terminalChord, deskActions, onFiles, onTerminal, onOwnTab }: SessionTools) {
  const { t } = useInterfaceTranslation();
  const tool = "text-muted-foreground";
  return (
    <div className="flex shrink-0 items-center gap-xs" data-desk-session-tools="true">
      {sleeping ? null : <PaneHeadChildren paneId={paneId} actions={deskActions} turnRow={false} />}
      {sleeping ? null : (
        // Its words live in its hint: at the panel's first width the head keeps its room for the session's path and name.
        <Hint label={`${t("desk.room.openOwn")} · ${t("desk.room.openOwnHint")}`}>
          <Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={t("desk.room.openOwn")} data-desk-session-own-tab="true" onClick={onOwnTab}><ArrowUpRightIcon /></Button>
        </Hint>
      )}
      <Hint label={t("desk.room.files")} shortcut={filesChord ?? undefined}>
        <FilesButton open={explorerOpen} data-desk-session-files="true" onClick={onFiles} />
      </Hint>
      {sleeping ? null : (
        <Hint label={t("desk.room.terminal")} shortcut={terminalChord ?? undefined}>
          <Button variant="ghost" size="icon-sm" aria-label={t("desk.room.terminal")} aria-pressed={terminalOpen} className={cn(tool, terminalOpen && "bg-secondary text-foreground")} data-desk-session-terminal="true" onClick={onTerminal}><SquareTerminalIcon /></Button>
        </Hint>
      )}
      {pane && !sleeping ? <SessionPaneMenu pane={pane} title={title} actions={deskActions} /> : null}
    </div>
  );
}

/**
 * `파일` as an icon, drawn pressed while its Explorer column shows on Desk's desk: a session's, and a Hide Bot thread's
 * replies tab's (Doop 12-04 ⑨, 3), one part so the two read alike. A menu's trigger passes its own props through.
 */
export function FilesButton({ open, menu = false, labelled = false, className, ...props }: ComponentProps<typeof Button> & { open: boolean; menu?: boolean; /** `📁 파일` in words, where a row of 개요 offers it beside other words (operator 2026-12-04). */ labelled?: boolean }) {
  const { t } = useInterfaceTranslation();
  // A menu's trigger says it is open by `aria-expanded`, which the menu sets; `aria-pressed` is a toggle's.
  const pressed = menu ? undefined : open;
  if (labelled) {
    return <Button variant="outline" size="sm" aria-pressed={pressed} className={cn("h-(--size-control-compact) gap-xxs px-xs text-caption font-normal text-subtle-foreground", open && "bg-secondary text-foreground", className)} {...props}><FolderIcon />{t("desk.room.files")}</Button>;
  }
  return <Button variant="ghost" size="icon-sm" aria-label={t("desk.room.files")} aria-pressed={pressed} className={cn("text-muted-foreground", open && "bg-secondary text-foreground", className)} {...props}><FolderIcon /></Button>;
}

/**
 * What the agent's own screen asks, at the conversation's end, answered in
 * place (PRD desk-2-ui D-11, B14, B34; Doop B4): the phone's own ask card
 * (`AskCardView`), its choices answered
 * through the phone's path, which types the keys the agent's screen takes;
 * one the computer cannot answer goes to the terminal. `직접 쓰기` under it
 * gives the keyboard to the input box below, for an answer of the
 * operator's own words.
 */
export function SessionAskCard({ onWrite, ...card }: Parameters<typeof AskCardView>[0] & { onWrite: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-w-0 flex-col gap-xs" data-desk-ask={card.ask.kind}>
      <AskCardView {...card} />
      {card.ask.answerable && card.answer !== "sent" ? (
        <div className="flex justify-end">
          <Button variant="text" size="inline" className="text-caption text-subtle-foreground" data-desk-question-write="true" onClick={onWrite}>{t("desk.room.writeOwn")}</Button>
        </div>
      ) : null}
    </div>
  );
}

/**
 * Where the input box stood for a session opened from its record, its pane
 * gone (feedback 2, frame K, 다): how long ago it ended and the app's
 * `이어서 하기` (`resume`, the session record row's button), or, when it
 * cannot resume, the one line the app gives why in its place.
 */
export function SessionRecordFoot({ endedAt, resume, blocked }: { endedAt: number | null; resume: ReactNode; blocked: string | null }) {
  const { t } = useInterfaceTranslation();
  const foot = useRef<HTMLDivElement>(null);
  useNoticeFloor(foot);
  return (
    <div ref={foot} className="flex min-w-0 shrink-0 items-center gap-xs border-t border-border px-md py-sm text-caption" data-desk-session-record-foot={blocked ? "blocked" : "resume"}>
      {/* `끝남 · <time>`, as frame K 다 reads it; the time is the app's elapsed time. */}
      <span className="flex shrink-0 items-center gap-xs text-muted-foreground" data-desk-session-record-ended="true">
        {t("desk.job.done")}
        {endedAt !== null ? <><span aria-hidden="true">·</span><Elapsed since={endedAt} className="font-mono" /></> : null}
      </span>
      {blocked ? <span className="min-w-0 flex-1 text-right text-muted-foreground" data-desk-session-resume-blocked="true">{blocked}</span> : <span className="ml-auto flex shrink-0 items-center">{resume}</span>}
    </div>
  );
}

/**
 * The head's `⋯` (PRD desk-2-ui B6, Doop ②): the pane head's own menu for
 * the session's pane, with Desk's opens, so a relative opens beside Desk.
 */
function SessionPaneMenu({ pane, title, actions }: { pane: PaneRow; title: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const menu = usePaneMenu(pane, title, actions);
  return (
    <>
      <Hint label={t("panes.actions", { name: title })}>
        <Button
          variant="ghost"
          size="icon-sm"
          className="shrink-0 text-muted-foreground"
          aria-haspopup="menu"
          data-desk-session-menu={pane.id}
          onClick={(event) => {
            const button = event.currentTarget.getBoundingClientRect();
            menu.openAt(button.left, button.bottom);
          }}
        >
          <EllipsisIcon />
        </Button>
      </Hint>
      {menu.menu}
    </>
  );
}
