import { ArrowUpRightIcon, ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, PanelRightIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { glanceGroup, glanceSessions, type DeskJob } from "../../desk";
import { startedBy, type RoomProject } from "../../deskBots";
import { DEFAULT_BOT } from "../../deskRoom";
import { oneRowPerShown } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskBotFilter, DeskGlance, DeskGlanceFile, DeskMission } from "../../snapshot";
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

/** The files 개요 shows before `› n개 더` (PRD Hide Bot 2 D-47, B51). */
export const GLANCE_FILE_ROWS = 3;

/** A mission that ended: listed behind `› 끝남 n`. */
const MISSION_ENDED: ReadonlySet<DeskMission["status"]> = new Set(["done", "cancelled"]);

/** What 개요 gathers for one bot (PRD Hide Bot 2 D-47): the missions its threads started, its sessions, its files. */
export type BotGlance = { missions: DeskJob[]; sessions: DeskJob[]; files: DeskGlanceFile[]; filesMore: number; names: ReadonlyMap<string, string> };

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
  // An older core counts every View past its list as Hide's, with no count by bot.
  const filesMore = glance.bot_files_more ? (glance.bot_files_more[bot] ?? 0) : bot === DEFAULT_BOT ? glance.files_more : 0;
  return { missions, sessions, files, filesMore, names };
}

/**
 * 개요's `프로젝트` (drawing ⑪ ②, ⑫): the room's projects (`roomProjects`), how many threads worked in none, the room's
 * filter, the project whose folder the Explorer lists now, which projects have a folder to open, and the presses.
 */
export type GlanceProjects = {
  listed: readonly RoomProject[];
  none: number;
  filter: DeskBotFilter | null;
  shown: string | null;
  opens: (project: string) => boolean;
  onFilter: (filter: DeskBotFilter | null) => void;
  onFiles: (project: string) => void;
};

/**
 * 개요, a bot room's right side while no thread or session is open there (PRD Hide Bot 2 D-28, D-47, B21, B50, B51;
 * drawings ⑬, ⑪ ②): with no tabs, from the top its 프로젝트, 미션, 세션 and 파일, each under its count; a mission or
 * session that ended and the files past the newest three fold behind one line that opens them in place, a section with
 * nothing is not drawn, and with nothing at all one line says so. `▯|` folds the whole panel, so the room's list takes
 * the room.
 */
export function GlancePanel({ glance, projects = null, threadLabel, onMission, onSession, onFile, onFold }: {
  glance: BotGlance;
  /** The room's projects; null on a core before many bots, whose one room has no project part. */
  projects?: GlanceProjects | null;
  /** A thread as a row names it, `#9 1.3.1 릴리스 준비됐어?`. */
  threadLabel: (thread: number) => string;
  /** A mission row: its Conductor's card, whose thread opens with that tab in front and the map beside it (B50). */
  onMission: (conductor: DeskJob, mission: string) => void;
  /** A session row: the thread that started it opens with its tab in front (B21). */
  onSession: (card: DeskJob) => void;
  onFile: (file: DeskGlanceFile) => void;
  onFold: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const { missions, sessions, files, filesMore, names } = glance;
  const projectRows = projects && projects.listed.length > 0 ? projects : null;
  const nothing = missions.length + sessions.length + files.length === 0 && projectRows === null;
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("desk.glance.title")} data-desk-glance={sessions.length}>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-md pr-xs">
        <h2 className="min-w-0 flex-1 truncate text-caption font-semibold text-foreground">{t("desk.glance.title")}</h2>
        <Hint label={t("desk.glance.fold")}>
          <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("desk.glance.fold")} data-desk-glance-fold="true" onClick={onFold}><PanelRightIcon /></Button>
        </Hint>
      </div>
      <div className="flex min-h-0 flex-1 flex-col gap-md overflow-y-auto px-xs py-sm">
        {nothing ? <Quiet data-desk-glance-empty="true">{t("desk.glance.empty")}</Quiet> : null}
        {projectRows ? <ProjectsPart projects={projectRows} /> : null}
        {missions.length > 0 ? (
          <Part label={t("desk.glance.missions", { count: missions.length })} kind="missions">
            <Folded rows={missions} ended={(card) => MISSION_ENDED.has(card.mission!.status)} more={(count) => t("desk.glance.ended", { count })} data="missions">
              {(card) => <MissionRow key={card.mission!.id} card={card} thread={card.thread == null ? null : threadLabel(card.thread)} onOpen={(mission) => onMission(card, mission)} />}
            </Folded>
          </Part>
        ) : null}
        {sessions.length > 0 ? (
          <Part label={t("desk.glance.sessions", { count: sessions.length })} kind="sessions">
            <Folded rows={sessions} ended={(card) => glanceGroup(card) === "idle"} more={(count) => t("desk.glance.ended", { count })} data="sessions">
              {(card) => <SessionRow key={card.pane_id} job={card} thread={card.thread == null ? null : threadLabel(card.thread)} onSession={onSession} />}
            </Folded>
          </Part>
        ) : null}
        {files.length > 0 ? (
          <Part label={t("desk.glance.files", { count: files.length + filesMore })} kind="files">
            <FileRows files={files} more={filesMore} names={names} onFile={onFile} />
          </Part>
        ) : null}
      </div>
    </section>
  );
}

/**
 * `프로젝트 n` (drawing ⑪ ②, ⑫): one row per project the room's threads worked in, the bot's working project first
 * with `일하는 곳`, then `프로젝트 없음` for the threads that worked in none. A row's press shows its threads alone in
 * the room, and pressed again every thread (the core's filter); its `파일` lists that project's folder in the
 * Explorer of the room's own desk, as a thread's does, and is off for a project gone from Hide, whose row is dimmed.
 */
function ProjectsPart({ projects }: { projects: GlanceProjects }) {
  const { t } = useInterfaceTranslation();
  const { listed, none, filter, shown, opens, onFilter, onFiles } = projects;
  const picked = filter === null ? null : filter.kind === "no_project" ? NO_PROJECT_ROW : filter.id;
  const toggle = (row: string) => onFilter(picked === row ? null : row === NO_PROJECT_ROW ? { kind: "no_project" } : { kind: "project", id: row });
  const count = listed.length + (none > 0 ? 1 : 0);
  return (
    <Part label={t("desk.glance.projects", { count })} kind="projects">
      {listed.map((project) => (
        <ProjectRow key={project.id} id={project.id} label={project.label} count={project.count} working={project.working} gone={project.gone} selected={picked === project.id} onPress={() => toggle(project.id)}
          files={<FilesButton open={shown === project.id} disabled={!opens(project.id)} className="pointer-events-auto relative shrink-0" data-desk-glance-project-files={project.id} onClick={() => onFiles(project.id)} />} />
      ))}
      {none > 0 ? <ProjectRow id={NO_PROJECT_ROW} label={t("deskBots.filter.none")} count={none} working={false} gone={false} quiet selected={picked === NO_PROJECT_ROW} onPress={() => toggle(NO_PROJECT_ROW)} files={null} /> : null}
    </Part>
  );
}

/** `프로젝트 없음`'s row: no project's id is this. */
const NO_PROJECT_ROW = "";

function ProjectRow({ id, label, count, working, gone, quiet = false, selected, onPress, files }: { id: string; label: string; count: number; working: boolean; gone: boolean; quiet?: boolean; selected: boolean; onPress: () => void; files: ReactNode }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className={cn("relative flex h-(--size-control) items-center gap-xs rounded-sm px-xs text-body", selected ? "bg-selected shadow-[inset_var(--size-selected-edge)_0_0_var(--primary)]" : "hover:bg-accent")} data-desk-glance-project={id || "none"} data-desk-glance-project-selected={selected ? "true" : undefined} data-desk-glance-project-gone={gone ? "true" : undefined}>
      <RowOverlayButton aria-label={t("deskBots.project.filter", { name: label })} aria-pressed={selected} hover={false} className="rounded-sm" onClick={onPress} />
      <span className={cn("pointer-events-none relative flex min-w-0 flex-1 items-center gap-xs", (gone || quiet) && "text-muted-foreground", gone && "opacity-(--opacity-dimmed)")}>
        <span className="min-w-0 truncate">{label}</span>
        {working ? <Badge variant="outline" className="shrink-0 text-micro font-normal text-muted-foreground" data-desk-glance-project-working="true">{t("desk.glance.working")}</Badge> : null}
      </span>
      <span className="pointer-events-none relative shrink-0 text-caption tabular-nums text-muted-foreground">{t("desk.glance.threads", { count })}</span>
      {files ?? <span aria-hidden="true" className="w-(--size-control-sm) shrink-0" />}
    </div>
  );
}

/** One of 개요's parts: its name with its count, then its rows. */
function Part({ label, kind, children }: { label: string; kind: string; children: ReactNode }) {
  return (
    <section aria-label={label} data-desk-glance-part={kind}>
      <h3 className="px-xs pb-xxs text-caption font-semibold text-muted-foreground">{label}</h3>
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

/** `› 끝남 n` or `› n개 더`: what a part folds, opened and closed in place. */
function MoreLine({ label, open, onToggle, data }: { label: string; open: boolean; onToggle: () => void; data: string }) {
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

/** The newest files, each with the session that opened it and when; the rest behind `› n개 더` (B51). */
function FileRows({ files, more, names, onFile }: { files: readonly DeskGlanceFile[]; more: number; names: ReadonlyMap<string, string>; onFile: (file: DeskGlanceFile) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const shown = open ? files : files.slice(0, GLANCE_FILE_ROWS);
  const folded = files.length - GLANCE_FILE_ROWS + more;
  const nameOf = (pane: string | null) => (pane === null ? null : (names.get(pane) ?? null));
  return (
    <>
      {shown.map((file) => {
        const by = nameOf(file.pane_id);
        return (
          <Hint key={`${file.device_id}:${file.checkout}:${file.id}`} label={file.label} side="left" content={<PreviewTile file={tileOf(file)} />}>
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
      })}
      {folded > 0 ? <MoreLine label={open && more > 0 ? t("desk.views.older") : t("desk.glance.more", { count: folded })} open={open} onToggle={() => setOpen(!open)} data="files" /> : null}
    </>
  );
}

/** One muted line where a tab has nothing to list. */
function Quiet({ children, ...props }: { children: React.ReactNode } & React.HTMLAttributes<HTMLParagraphElement>) {
  return <p className="px-xs py-sm text-caption text-muted-foreground" {...props}>{children}</p>;
}

/**
 * The way back above the session open beside Desk: `‹ 한눈에 › <session>`.
 * `‹ 한눈에` closes the session, as Esc does, and 한눈에 stands there again.
 */
export function GlanceCrumb({ title, lead = null, onBack }: { title: string; lead?: React.ReactNode; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("desk.glance.back")} className="flex h-(--size-tab-strip) shrink-0 items-center gap-xxs border-b border-border px-xs text-caption text-muted-foreground" data-desk-glance-crumb="true">
      <Hint label={t("desk.glance.back")} shortcut="Esc">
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
      <Hint label={t("deskBots.quick.back", { thread })} shortcut="Esc">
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
