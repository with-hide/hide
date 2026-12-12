import { ArrowUpRightIcon, EllipsisIcon, FolderIcon, ListIcon, MoonIcon } from "lucide-react";
import { useMemo, useRef, type ComponentProps, type ReactNode } from "react";
import type { Actions } from "../../actions";
import type { DeskJob, DeskPullRequest } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionWorkedIn } from "../../missions";
import { PaneHeadChildren } from "../../PaneHeaderBand";
import { ConversationToggle, PaneHeadBar } from "../../PaneHead";
import { PaneMissionChip, usePaneMission } from "../../PaneMissionChip";
import { PanePlanChip } from "../../PanePlanChip";
import { useShellStore } from "../../store";
import { DeviceChip } from "../device-chip";
import { Elapsed } from "../elapsed";
import { MadeParts } from "../made-parts";
import { AncestorPath, usePaneMenu } from "../../PaneRelations";
import { useNoticeFloor } from "../../noticeFloor";
import type { AgentRow, PaneRow } from "../../snapshot";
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
 * B47; operator decision 2026-12-10, mockup B of thread #80): the pane head's
 * one row (`PaneHeadBar`), so a session reads alike in its pane and beside a
 * Hide Bot thread. On the left the session as the pane head draws it, its
 * status, its agent, its ancestors (each opening that session beside Desk)
 * and its work name as the sidebar row names it, `Conductor` after it when it
 * conducts a mission; then what is to know of it, the machine when it is
 * another device (this machine is never named) and a device that is not
 * connected; then what it made in the pane head's order (`MadeParts`): its
 * `뷰 N개` (`views`), its work (the chip of the mission it conducts or works a
 * node of, and its plan chip), its PR mark (`pr`). On the right its tools
 * (`SessionHeadTools`); `‹ 한눈에` above it closes it, so it has no `✕` of
 * its own. Short of room the mission's chip folds first, below the narrow
 * pane head, since the thread's list at the left names it too; `뷰 N개` and
 * the PR mark below the tight one; the title gives up its width before both.
 *
 * A session whose pane is gone, opened from its record (`ended`, feedback 2,
 * frame K), reads `끝남` after its title and has no tools: no pane, terminal,
 * files or menu; its row names its machine and its pull requests.
 */
export function SessionHead({ job, row, machine, disconnected, ended = null, views = null, pr = null, ...tools }: SessionTools & {
  /** The core's card of the session, absent before it arrives and once its row is gone (PRD desk-2-ui B6, B43). */
  job: DeskJob | null;
  row: AgentRow | null;
  /** The machine's name when the session runs on another device; null on this machine. */
  machine: string | null;
  disconnected: boolean;
  /** The pull requests of a session opened from its record, its pane gone; null for a session with a pane. */
  ended?: { pulls: readonly DeskPullRequest[] } | null;
  /** Its `뷰 N개` chip (`SessionViews`). */
  views?: ReactNode;
  /** Its PR mark (`SessionPrMark`). */
  pr?: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const { paneId, title, pane, sleeping, deskActions } = tools;
  const conducts = usePaneMission(paneId);
  // The record is picked from the store and the pair made from it here: a selector making a new pair on each read
  // would never settle.
  const rest = useShellStore((s) => s.rest);
  const agentId = job?.agent_id ?? null;
  const works = useMemo(() => (row && !conducts ? missionWorkedIn(rest, row, agentId) : null), [rest, row, conducts, agentId]);
  const lead = job ? <JobLead job={job} /> : row ? <><StatusMark mark={row.mark} /><AgentMark kind={row.agent_kind} /></> : null;
  // The mission's chip is the pane head's own chip, its hover card the Conductor pane's, as a thread's replies draw a
  // mission their session leads.
  const work = conducts ? <PaneMissionChip paneId={paneId} mission={conducts} actions={deskActions} /> : (
    <>
      {works ? <PaneMissionChip paneId={works.mission.conductor.pane_id} mission={works.mission} actions={deskActions} /> : null}
      {sleeping ? null : <PanePlanChip paneId={paneId} actions={deskActions} />}
    </>
  );
  const pulls = ended?.pulls ?? [];
  return (
    <PaneHeadBar
      data-desk-session-head={ended ? "ended" : sleeping ? "sleeping" : (job?.state ?? "pending")}
      left={<>
        {sleeping ? <MoonIcon aria-label={t("desk.job.sleeping")} className="size-(--size-icon-sm) shrink-0 text-muted-foreground" data-desk-session-asleep="true" /> : lead}
        {pane ? <AncestorPath pane={pane} actions={deskActions} /> : null}
        <Hint label={title} reveals>
          <span className="min-w-0 truncate text-foreground" aria-current="page" data-desk-session-title="true">{title}</span>
        </Hint>
        {/* A Conductor's session says so in the word alone, as the thread's list names a Conductor's line, one grey step
            under the title so the two never read as one name. */}
        {conducts ? <span className="shrink-0 text-subtle-foreground" data-desk-session-conductor="true">{t("mission.conductor")}</span> : null}
        {ended ? <span className="shrink-0" data-desk-session-ended="true">{t("desk.job.done")}</span> : null}
        {machine ? <DeviceChip label={machine} variant="inline" className="shrink-0" /> : null}
        {disconnected ? <span className="shrink-0 text-warning" data-desk-session-disconnected="true">{t("desk.room.disconnected")}</span> : null}
        <MadeParts
          views={views ? <span className="contents pane-head-tight:hidden">{views}</span> : null}
          work={<span className="contents pane-head-narrow:hidden" data-desk-session-mission={conducts?.id ?? works?.mission.id}>{work}</span>}
          pr={pr || pulls.length > 0 ? <span className="contents pane-head-tight:hidden">{pr}{pulls.map((pull) => <EndedPull key={pull.number} pull={pull} />)}</span> : null}
        />
      </>}
    >
      {ended ? null : <SessionHeadTools {...tools} />}
    </PaneHeadBar>
  );
}

/** A pull request of a session opened from its record, as its record keeps it: its number and state. */
function EndedPull({ pull }: { pull: DeskPullRequest }) {
  return (
    <Badge variant="secondary" className="gap-xxs" data-desk-session-pr={pull.number}>
      <PrMark state={pull.state} compact />#{pull.number}
    </Badge>
  );
}

/**
 * The tools at a Desk session head's right, in the pane head's order: the switch between its conversation and its
 * terminal (`ConversationToggle`, hidden while it sleeps, which shows its conversation), the children chip on a
 * parent, ↗ to its own tab, `파일` as an icon and the pane's menu. Desk's head has no turn row under it, so it holds the
 * children chip in every turn row mode.
 */
function SessionHeadTools({ paneId, title, pane, sleeping, explorerOpen, terminalOpen = false, filesChord, terminalChord, deskActions, onFiles, onTerminal, onOwnTab }: SessionTools) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex shrink-0 items-center gap-xs" data-desk-session-tools="true">
      {sleeping ? null : <ConversationToggle shown={!terminalOpen} chord={terminalChord} onToggle={onTerminal} data-desk-session-terminal="true" />}
      {sleeping ? null : <PaneHeadChildren paneId={paneId} actions={deskActions} turnRow={false} />}
      {sleeping ? null : (
        // Its words live in its hint: at the panel's first width the head keeps its room for the session's path and name.
        <Hint label={`${t("desk.room.openOwn")} · ${t("desk.room.openOwnHint")}`}>
          <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("desk.room.openOwn")} data-desk-session-own-tab="true" onClick={onOwnTab}><ArrowUpRightIcon /></Button>
        </Hint>
      )}
      <Hint label={t("desk.room.files")} shortcut={filesChord ?? undefined}>
        <FilesButton open={explorerOpen} data-desk-session-files="true" onClick={onFiles} />
      </Hint>
      {pane && !sleeping ? <SessionPaneMenu pane={pane} title={title} actions={deskActions} /> : null}
    </div>
  );
}

/**
 * `파일` as an icon, drawn pressed while its file tree shows: a session's, and a Hide Bot thread's replies tab's (Doop
 * 12-04 ⑨, 3), one part so the two read alike. A menu's trigger passes its own props through. `back`, in a list
 * column's head (`ListHead`, mission-152): the tree stands in that same column, so while it shows the button is the list
 * icon that turns the column back to its list, named so. `disabled` draws it dimmed and pressing nothing, its hint still
 * reachable (`aria-disabled`): a thread that touched no project has no tree to show.
 */
export function FilesButton({ open, menu = false, labelled = false, back = false, disabled = false, className, onClick, ...props }: ComponentProps<typeof Button> & { open: boolean; menu?: boolean; /** `📁 파일` in words, where a row of 개요 offers it beside other words (operator 2026-12-04). */ labelled?: boolean; back?: boolean }) {
  const { t } = useInterfaceTranslation();
  // A menu's trigger says it is open by `aria-expanded`, which the menu sets; `aria-pressed` is a toggle's.
  const pressed = menu ? undefined : open;
  if (labelled) {
    return <Button variant="outline" size="sm" aria-pressed={pressed} className={cn("h-(--size-control-compact) gap-xxs px-xs text-caption font-normal text-subtle-foreground", open && "bg-secondary text-foreground", className)} disabled={disabled} onClick={onClick} {...props}><FolderIcon />{t("desk.room.files")}</Button>;
  }
  if (back) {
    return (
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={open ? t("panes.lane.toList") : t("desk.room.files")}
        aria-disabled={disabled || undefined}
        className={cn("shrink-0 text-muted-foreground aria-disabled:opacity-(--opacity-disabled) aria-disabled:hover:bg-transparent aria-disabled:hover:text-muted-foreground", className)}
        data-list-files={disabled ? "off" : open ? "tree" : "list"}
        onClick={disabled ? (event) => event.preventDefault() : onClick}
        {...props}
      >
        {open ? <ListIcon /> : <FolderIcon />}
      </Button>
    );
  }
  return <Button variant="ghost" size="icon-sm" aria-label={t("desk.room.files")} aria-pressed={pressed} className={cn("text-muted-foreground", open && "bg-secondary text-foreground", className)} disabled={disabled} onClick={onClick} {...props}><FolderIcon /></Button>;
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
