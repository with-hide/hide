import { ArrowUpRightIcon, ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, HashIcon, PanelRightIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { glanceGroup, glanceSessions, type DeskJob } from "../../desk";
import { roomGroups, startedBy, type RoomGroup } from "../../deskBots";
import { oneRowPerShown } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskBotFilter, DeskBotPart, DeskGlance, DeskGlanceFile, DeskMission, DeskPartThread } from "../../snapshot";
import { Elapsed } from "../elapsed";
import { MissionRowFace } from "../mission-chip";
import { Button } from "../ui/button";
import { Badge } from "../ui/badge";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { JobLead, JobLine, UnseenMark } from "./desk-job-card";
import { FilesButton } from "./desk-session";
import { ViewMark } from "./output-shelf";
import { PreviewTile, tileOf } from "./preview-tile";

/** The files and the threads a project of 개요 shows before `› n개 더` (PRD Hide Bot 2 D-47, B51; operator 2026-12-04). */
export const GLANCE_FILE_ROWS = 3;
export const GLANCE_THREAD_ROWS = 3;

/** A mission that ended: listed behind `› 끝남 n`. */
const MISSION_ENDED: ReadonlySet<DeskMission["status"]> = new Set(["done", "cancelled"]);

/** What 개요 gathers for one bot (PRD Hide Bot 2 D-47): the missions its threads started, its sessions, its files, and each pane's session name. */
export type BotGlance = { missions: DeskJob[]; sessions: DeskJob[]; files: DeskGlanceFile[]; names: ReadonlyMap<string, string> };

/**
 * 개요's rows for bot `bot`: each mission a Conductor its threads started leads (once), the other sessions its threads
 * started (a Conductor is its mission's row, the operator's own session, D-26, D-39), and the Views its threads and
 * sessions opened, newest first after the ones not looked at (the core's order).
 */
export function botGlance(glance: DeskGlance, cards: readonly DeskJob[], bot: string): BotGlance {
  const own = (card: DeskJob) => startedBy(card) === bot;
  const missions: DeskJob[] = [];
  for (const card of cards) {
    if (card.mission && own(card) && !missions.some((one) => one.mission?.id === card.mission?.id)) missions.push(card);
  }
  const sessions = glanceSessions(glance.sessions, cards).filter((card) => own(card) && !card.mission);
  // The core keeps a file once per thread that opened it, for each thread's chips; the room lists it once.
  const files = oneRowPerShown(glance.files.filter((file) => startedBy(file) === bot));
  // A file names the session that opened it, a mission's Conductor among them.
  const names = new Map(cards.flatMap((card) => (card.pane_id ? [[card.pane_id, card.title] as const] : [])));
  return { missions, sessions, files, names };
}

/** One project's part of 개요, `프로젝트 없음` when `project` is null (`roomGroups`). */
export type GlanceGroup = RoomGroup<DeskJob, DeskGlanceFile>;

/**
 * 개요's projects (operator 2026-12-04): the room's groups (`roomGroups`), the room's filter, the project whose folder
 * the Explorer lists now, which projects have a folder to open, and the presses; `onFilter` is null on a core before
 * many bots, which keeps no filter.
 */
export type GlanceProjects = {
  groups: readonly GlanceGroup[];
  filter: DeskBotFilter | null;
  shown: string | null;
  opens: (project: string) => boolean;
  onFilter: ((filter: DeskBotFilter | null) => void) | null;
  onFiles: (project: string) => void;
};

/**
 * 개요's projects drawn with nothing to press, for a scene that shows the room without a core: the parts a core would
 * send (`parts`, none by default), then every project a card runs in under the card's name, a file lying where the
 * session that opened it runs.
 */
export function sceneProjects(glance: BotGlance, parts: readonly DeskBotPart[] = []): GlanceProjects {
  const cards = [...glance.sessions, ...glance.missions];
  const fileProject = (file: DeskGlanceFile) => {
    const project = cards.find((card) => card.pane_id !== null && card.pane_id === file.pane_id)?.project;
    return project?.workspace_id ? { id: project.workspace_id, label: project.label } : null;
  };
  return { groups: roomGroups(parts, glance, fileProject), filter: null, shown: null, opens: () => false, onFilter: null, onFiles: () => undefined };
}

/**
 * 개요, a bot room's right side while no thread or session is open there (PRD Hide Bot 2 D-28, D-47, B21, B50, B51;
 * operator 2026-12-04, drawing `overview-by-project-approved`): the bot's `자동화 N` at the top, then one part per project, the start folder's first, then by
 * threads, then `프로젝트 없음`; under each only what it has, its sessions (내 차례, then at work, then the ended ones
 * behind `› 끝남 n`), missions, files and newest threads, the files and threads past three behind `› n개 더`. With the
 * room filtered only that project's part stands. A start folder with nothing yet says where a post starts, and with
 * nothing at all one line says what gathers here. `▯|` folds the whole panel, so the room's list takes the room. A
 * part about the whole bot (an automation's) would stand above the projects.
 */
export function GlancePanel({ glance, projects, automations = null, threadLabel, onThread, onMission, onSession, onFile, onFold }: {
  glance: Pick<BotGlance, "sessions" | "names">;
  projects: GlanceProjects;
  /** The bot's `자동화 N` part, drawn above its projects (PRD bot-automation B5): it is the bot's, not one project's. */
  automations?: ReactNode;
  /** A thread as a row names it, `#9 1.3.1 릴리스 준비됐어?`. */
  threadLabel: (thread: number) => string;
  /** A thread row: that thread opens. */
  onThread: (thread: number) => void;
  /** A mission row: its Conductor's card, whose thread opens with that tab in front and the map beside it (B50). */
  onMission: (conductor: DeskJob, mission: string) => void;
  /** A session row: the thread that started it opens with its tab in front (B21). */
  onSession: (card: DeskJob) => void;
  onFile: (file: DeskGlanceFile) => void;
  onFold: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const { groups, filter } = projects;
  const picked = filter === null ? undefined : filter.kind === "no_project" ? null : filter.id;
  const shown = picked === undefined ? groups : groups.filter((group) => (group.project?.id ?? null) === picked);
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("desk.glance.title")} data-desk-glance={glance.sessions.length}>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-md pr-xs">
        <h2 className="min-w-0 flex-1 truncate text-caption font-semibold text-foreground">{t("desk.glance.title")}</h2>
        <Hint label={t("desk.glance.fold")}>
          <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("desk.glance.fold")} data-desk-glance-fold="true" onClick={onFold}><PanelRightIcon /></Button>
        </Hint>
      </div>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
        {automations ? <div className="border-b border-border px-xs pb-sm pt-xs">{automations}</div> : null}
        {shown.length === 0 && !automations ? <Quiet data-desk-glance-empty="true">{t("desk.glance.empty")}</Quiet> : null}
        {shown.map((group) => (
          <ProjectPart key={group.project?.id ?? NO_PROJECT_ROW} group={group} projects={projects} selected={picked !== undefined} names={glance.names} threadLabel={threadLabel} onThread={onThread} onMission={onMission} onSession={onSession} onFile={onFile} />
        ))}
      </div>
    </section>
  );
}

/** `프로젝트 없음`'s part: no project's id is this. */
const NO_PROJECT_ROW = "";

/**
 * One project's part: its head, whose press shows its threads alone in the room and pressed again every thread (the
 * core's filter), with `시작 폴더` on the bot's start folder, its thread count and `📁 파일`, which lists its folder in
 * the Explorer of the room's own desk as a thread's does and is off for a project gone from Hide, whose head is dimmed;
 * then its rows, each group only when it has one.
 */
function ProjectPart({ group, projects, selected, names, threadLabel, onThread, onMission, onSession, onFile }: {
  group: GlanceGroup;
  projects: GlanceProjects;
  selected: boolean;
  names: ReadonlyMap<string, string>;
  threadLabel: (thread: number) => string;
  onThread: (thread: number) => void;
  onMission: (conductor: DeskJob, mission: string) => void;
  onSession: (card: DeskJob) => void;
  onFile: (file: DeskGlanceFile) => void;
}) {
  const { t } = useInterfaceTranslation();
  const { project, start, count, threads, sessions, missions, files } = group;
  const { shown, opens, onFilter, onFiles } = projects;
  const id = project?.id ?? NO_PROJECT_ROW;
  const label = project?.label ?? t("deskBots.filter.none");
  const gone = project?.gone ?? false;
  const own: DeskBotFilter = project ? { kind: "project", id: project.id } : { kind: "no_project" };
  const press = onFilter ? () => onFilter(selected ? null : own) : null;
  // Its threads past the ten the core sent are in the room's list once filtered to it, where the head's press goes; a
  // part already filtered to has them all beside it (review round 1, O1).
  const rest = onFilter && !selected ? () => onFilter(own) : null;
  // A start folder Hide no longer lists starts nothing there: a new thread starts in no project (review round 3). A
  // thread of the bot's there counts though no row of it is in the window (the core's count).
  const waiting = start && !gone && count + sessions.length + missions.length + files.length === 0;
  return (
    <section className="border-b border-border px-xs pb-sm pt-xs" aria-label={label} data-desk-glance-project={id || "none"} data-desk-glance-project-selected={selected ? "true" : undefined} data-desk-glance-project-gone={gone ? "true" : undefined}>
      <div className={cn("relative flex h-(--size-control) items-center gap-xs rounded-sm px-xs text-body", selected ? "bg-selected shadow-[inset_var(--size-selected-edge)_0_0_var(--primary)]" : press && "hover:bg-accent")}>
        {press ? <RowOverlayButton aria-label={t("deskBots.project.filter", { name: label })} aria-pressed={selected} hover={false} className="rounded-sm" data-desk-glance-project-filter={id || "none"} onClick={press} /> : null}
        <span className={cn("pointer-events-none relative flex min-w-0 flex-1 items-center gap-xs font-semibold", project ? "text-foreground" : "text-muted-foreground", gone && "text-muted-foreground opacity-(--opacity-dimmed)")}>
          <span className="min-w-0 truncate">{label}</span>
          {start ? <Badge variant="outline" className="shrink-0 text-micro font-normal text-muted-foreground" data-desk-glance-project-working="true">{t("desk.glance.working")}</Badge> : null}
        </span>
        <span className="pointer-events-none relative shrink-0 text-caption tabular-nums text-muted-foreground">{t("desk.glance.threads", { count })}</span>
        {project ? <FilesButton labelled open={shown === project.id} disabled={!opens(project.id)} className="pointer-events-auto relative shrink-0" data-desk-glance-project-files={project.id} onClick={() => onFiles(project.id)} /> : null}
      </div>
      {waiting ? <Quiet data-desk-glance-start="true">{t("desk.glance.startHere")}</Quiet> : null}
      {sessions.length > 0 ? (
        <Part label={t("desk.glance.sessions", { count: sessions.length })} kind="sessions">
          <Folded rows={sessions} ended={(card) => glanceGroup(card) === "idle"} more={(count) => t("desk.glance.ended", { count })} data="sessions">
            {(card) => <SessionRow key={card.pane_id} job={card} thread={card.thread == null ? null : threadLabel(card.thread)} onSession={onSession} />}
          </Folded>
        </Part>
      ) : null}
      {missions.length > 0 ? (
        <Part label={t("desk.glance.missions", { count: missions.length })} kind="missions">
          <Folded rows={missions} ended={(card) => MISSION_ENDED.has(card.mission!.status)} more={(count) => t("desk.glance.ended", { count })} data="missions">
            {(card) => <MissionRow key={card.mission!.id} card={card} thread={card.thread == null ? null : threadLabel(card.thread)} onOpen={(mission) => onMission(card, mission)} />}
          </Folded>
        </Part>
      ) : null}
      {files.length > 0 ? (
        <Part label={t("desk.glance.files", { count: files.length })} kind="files">
          <Capped rows={files} cap={GLANCE_FILE_ROWS} data="files">
            {(file) => <FileRow key={`${file.device_id}:${file.checkout}:${file.id}`} file={file} names={names} onFile={onFile} />}
          </Capped>
        </Part>
      ) : null}
      {threads.length > 0 ? (
        <Part label={t("desk.glance.recent")} kind="threads">
          <Capped rows={threads} cap={GLANCE_THREAD_ROWS} total={count} onRest={rest} data="threads">
            {(row) => <ThreadRow key={row.number} row={row} onOpen={() => onThread(row.number)} />}
          </Capped>
        </Part>
      ) : null}
    </section>
  );
}

/** One of 개요's parts: its name with its count, then its rows. */
function Part({ label, kind, children }: { label: string; kind: string; children: ReactNode }) {
  return (
    <section className="pt-xs" aria-label={label} data-desk-glance-part={kind}>
      <h3 className="px-xs pb-xxs text-caption text-muted-foreground">{label}</h3>
      {children}
    </section>
  );
}

/** A part's rows still under way, then the ended ones behind `› 끝남 n`, which a press opens in place. */
function Folded<Row>({ rows, ended, more, data, children }: { rows: readonly Row[]; ended: (row: Row) => boolean; more: (count: number) => string; data: string; children: (row: Row) => ReactNode }) {
  const [open, setOpen] = useState(false);
  const going = rows.filter((row) => !ended(row));
  const done = rows.filter(ended);
  return (
    <>
      {going.map(children)}
      {done.length > 0 ? <MoreLine label={more(done.length)} open={open} onToggle={() => setOpen(!open)} data={data} /> : null}
      {open ? done.map(children) : null}
    </>
  );
}

/**
 * `› 끝남 n` or `› n개 더`: what a part folds, opened and closed in place; with no `open`, a press that lists the rest
 * somewhere else (the room's list) and opens nothing here.
 */
function MoreLine({ label, open, onToggle, data }: { label: string; open?: boolean; onToggle: () => void; data: string }) {
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <RowButton className="gap-xxs py-xxs text-caption text-muted-foreground" aria-expanded={open} data-desk-glance-more={data} onClick={onToggle}>
      <span className="flex size-(--size-icon) shrink-0 items-center justify-center"><Chevron aria-hidden="true" className="size-(--size-icon-sm)" /></span>
      {label}
    </RowButton>
  );
}

/**
 * A mission the bot's thread started (B50, Doop ⑬): a plain row as a session's is, the whole row opening its map, the
 * thread it came from at its end.
 */
function MissionRow({ card, thread, onOpen }: { card: DeskJob; thread: string | null; onOpen: (mission: string) => void }) {
  const mission = card.mission!;
  return (
    <RowButton className="items-start gap-xs py-xs" aria-label={mission.title} data-desk-glance-mission={mission.id} onClick={() => onOpen(mission.id)}>
      <MissionRowFace mission={mission} end={thread ? <ThreadLabel label={thread} /> : null} />
    </RowButton>
  );
}

/** The thread a row came from, at its end in muted words. */
function ThreadLabel({ label }: { label: string }) {
  return <span className="max-w-[45%] shrink-0 truncate text-caption text-muted-foreground" data-desk-glance-thread={label}>{label}</span>;
}

/** A session the bot started: its marks, its name and the thread that started it, and under them what it does or asks. */
function SessionRow({ job, thread, onSession }: { job: DeskJob; thread: string | null; onSession: (card: DeskJob) => void }) {
  return (
    <RowButton className={cn("items-start gap-xs py-xs", job.disconnected && "opacity-(--opacity-dimmed)")} data-desk-glance-session={job.pane_id} data-desk-glance-group={glanceGroup(job)} data-desk-glance-disconnected={job.disconnected ? "true" : undefined} onClick={() => onSession(job)}>
      <span className="flex h-(--size-sidebar-line) shrink-0 items-center gap-xs"><JobLead job={job} /></span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-center gap-xs">
          <span className="min-w-0 flex-1 truncate text-body text-foreground">{job.title}</span>
          {thread ? <span className="max-w-[45%] shrink-0 truncate text-caption text-muted-foreground" data-desk-glance-thread={thread}>{thread}</span> : null}
        </span>
        <JobLine job={job} place={false} stateWord={false} />
      </span>
    </RowButton>
  );
}

/**
 * The first `cap` rows, the rest behind `› n개 더`, which counts every row past them, `total` of them where the core
 * counts more than it sent (B51). A press opens the rest in place when every one is here; when the core sent fewer
 * than it counts, the press is `onRest`, which lists them all elsewhere, and with none the line is left out.
 */
function Capped<Row>({ rows, cap, total = rows.length, onRest = null, data, children }: { rows: readonly Row[]; cap: number; total?: number; onRest?: (() => void) | null; data: string; children: (row: Row) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const folded = Math.max(total, rows.length) - cap;
  const cut = total > rows.length;
  const label = t("desk.glance.more", { count: folded });
  return (
    <>
      {(open && !cut ? rows : rows.slice(0, cap)).map(children)}
      {folded <= 0 ? null : !cut ? <MoreLine label={label} open={open} onToggle={() => setOpen(!open)} data={data} /> : onRest ? <MoreLine label={label} onToggle={onRest} data={data} /> : null}
    </>
  );
}

/** A file: its mark and name, the session that opened it and when, and its tile on hover (B51). */
function FileRow({ file, names, onFile }: { file: DeskGlanceFile; names: ReadonlyMap<string, string>; onFile: (file: DeskGlanceFile) => void }) {
  const by = file.pane_id === null ? null : (names.get(file.pane_id) ?? null);
  return (
    <Hint label={file.label} side="left" content={<PreviewTile file={tileOf(file)} />}>
      <RowButton className="gap-xs text-body" data-desk-glance-file={file.id} data-desk-glance-unseen={file.seen ? undefined : "true"} onClick={() => onFile(file)}>
        <span className="flex size-(--size-icon) shrink-0 items-center justify-center"><ViewMark output={file} /></span>
        <span className="min-w-0 flex-1 truncate text-foreground">{file.label}</span>
        <span className="flex max-w-[45%] shrink-0 items-center gap-xxs text-caption text-muted-foreground" data-desk-glance-by={file.pane_id ?? "bot"}>
          {by ? <span className="min-w-0 truncate">{by}</span> : null}
          {by && file.opened_at_unix_ms ? <span aria-hidden="true">·</span> : null}
          {file.opened_at_unix_ms ? <Elapsed since={file.opened_at_unix_ms} className="shrink-0" /> : null}
        </span>
        {file.seen ? null : <UnseenMark />}
      </RowButton>
    </Hint>
  );
}

/** A thread of the project, newest first: `#`, its title, its replies and when it last moved; a press opens it. */
function ThreadRow({ row, onOpen }: { row: DeskPartThread; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <RowButton className="gap-xs text-body" data-desk-glance-recent={row.number} onClick={onOpen}>
      <span className="flex size-(--size-icon) shrink-0 items-center justify-center text-muted-foreground"><HashIcon aria-hidden="true" className="size-(--size-icon-sm)" /></span>
      <span className="min-w-0 flex-1 truncate text-foreground">{row.title}</span>
      <span className="flex shrink-0 items-center gap-xxs text-caption text-muted-foreground">
        {row.replies > 0 ? <span>{t("desk.list.replies", { count: row.replies })}</span> : null}
        {row.replies > 0 ? <span aria-hidden="true">·</span> : null}
        <Elapsed since={row.last_at_unix_ms} className="shrink-0" />
      </span>
    </RowButton>
  );
}

/** One muted line where a tab has nothing to list. */
function Quiet({ children, ...props }: { children: React.ReactNode } & React.HTMLAttributes<HTMLParagraphElement>) {
  return <p className="px-xs py-sm text-caption text-muted-foreground" {...props}>{children}</p>;
}

/**
 * The way back above the session open beside Desk: `‹ 한눈에 › <session>`.
 * `‹ 한눈에` closes the session and 한눈에 stands there again; Escape does not.
 */
export function GlanceCrumb({ title, lead = null, onBack }: { title: string; lead?: React.ReactNode; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("desk.glance.back")} className="flex h-(--size-tab-strip) shrink-0 items-center gap-xxs border-b border-border px-xs text-caption text-muted-foreground" data-desk-glance-crumb="true">
      <Hint label={t("desk.glance.back")}>
        <Button variant="ghost" size="sm" className="h-(--size-control-compact) gap-xxs px-xs text-caption font-normal text-subtle-foreground" data-desk-glance-back="true" onClick={onBack}>
          <ChevronLeftIcon aria-hidden="true" />
          {t("desk.glance.title")}
        </Button>
      </Hint>
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      {lead}
      <span className="min-w-0 truncate text-foreground" aria-current="page">{title}</span>
    </nav>
  );
}

/**
 * A quick view's head (PRD Hide Bot 2 D-28, B23, B24; drawing ④): `‹ <thread>` going back to the thread whose chip
 * opened the session, `잠깐 보기` saying it is only a look, and `↗ 탭으로` going to the session's own tab.
 */
export function QuickViewCrumb({ thread, onBack, onOwnTab }: { thread: string; onBack: () => void; onOwnTab: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("deskBots.quick.back", { thread })} className="flex h-(--size-tab-strip) shrink-0 items-center gap-xxs border-b border-border px-xs text-caption text-muted-foreground" data-desk-quick-crumb="true">
      <Hint label={t("deskBots.quick.back", { thread })}>
        <Button variant="ghost" size="sm" className="h-(--size-control-compact) min-w-0 gap-xxs px-xs text-caption font-normal text-foreground" data-desk-quick-back="true" onClick={onBack}>
          <ChevronLeftIcon aria-hidden="true" />
          <span className="min-w-0 truncate">{thread}</span>
        </Button>
      </Hint>
      <span className="ml-auto shrink-0 px-xs" data-desk-quick-word="true">{t("deskBots.quick.word")}</span>
      <Button variant="ghost" size="sm" className="h-(--size-control-compact) shrink-0 gap-xxs px-xs text-caption font-normal text-subtle-foreground" data-desk-quick-own-tab="true" onClick={onOwnTab}>
        <ArrowUpRightIcon aria-hidden="true" />
        {t("deskBots.quick.ownTab")}
      </Button>
    </nav>
  );
}
