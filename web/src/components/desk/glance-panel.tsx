import { ArrowUpRightIcon, ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, FileIcon, FolderIcon, PanelRightIcon, SettingsIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { DeskJob } from "../../desk";
import { roomProjects, startedBy, type RoomProject } from "../../deskBots";
import { oneRowPerShown } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskBotFilter, DeskBotPart, DeskGlance, DeskGlanceFile, DeskMission } from "../../snapshot";
import { Elapsed } from "../elapsed";
import { MissionRowFace } from "../mission-chip";
import { Button } from "../ui/button";
import { Badge } from "../ui/badge";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { KindIcon } from "../kind-mark";
import { UnseenMark } from "./desk-job-card";
import { FilesButton } from "./desk-session";
import { ViewMark } from "./output-shelf";
import { PreviewTile, tileOf } from "./preview-tile";

/** The files 개요 shows before `› n개 더` (PRD Hide Bot 2 D-47, B51; operator 2026-12-04). */
export const GLANCE_FILE_ROWS = 3;

/** A mission that ended: listed behind `› 끝남 n`. */
const MISSION_ENDED: ReadonlySet<DeskMission["status"]> = new Set(["done", "cancelled"]);

/** What 개요 gathers for one bot (PRD Hide Bot 2 D-47): the missions its threads started, its files, and each pane's session name. */
export type BotGlance = { missions: DeskJob[]; files: DeskGlanceFile[]; names: ReadonlyMap<string, string> };

/**
 * 개요's rows for bot `bot`: each mission a Conductor its threads started leads (once), and the Views its threads and
 * the sessions they started opened, newest first after the ones not looked at (the core's order).
 */
export function botGlance(glance: Pick<DeskGlance, "files">, cards: readonly DeskJob[], bot: string): BotGlance {
  const missions: DeskJob[] = [];
  for (const card of cards) {
    if (card.mission && startedBy(card) === bot && !missions.some((one) => one.mission?.id === card.mission?.id)) missions.push(card);
  }
  // The core keeps a file once per thread that opened it, for each thread's chips; the room lists it once.
  const files = oneRowPerShown(glance.files.filter((file) => startedBy(file) === bot));
  // A file names the session that opened it, a mission's Conductor among them.
  const names = new Map(cards.flatMap((card) => (card.pane_id ? [[card.pane_id, card.title] as const] : [])));
  return { missions, files, names };
}

/**
 * 개요's projects (mission-134 decision 2): one row each (`roomProjects`), the room's filter, the project whose folder
 * the Explorer lists now, which projects have a folder to open, and the presses; `onFilter` is null on a core before
 * many bots, which keeps no filter.
 */
export type GlanceProjects = {
  rows: readonly RoomProject[];
  filter: DeskBotFilter | null;
  shown: string | null;
  opens: (project: string) => boolean;
  onFilter: ((filter: DeskBotFilter | null) => void) | null;
  onFiles: (project: string) => void;
};

/**
 * 개요's projects drawn with nothing to press, for a scene that shows the room without a core: the parts a core would
 * send (`parts`, none by default), then every project a mission runs in.
 */
export function sceneProjects(glance: Pick<BotGlance, "missions">, parts: readonly DeskBotPart[] = []): GlanceProjects {
  const lies = glance.missions.map((card) => (card.project.workspace_id ? { id: card.project.workspace_id, label: card.project.label } : null));
  return { rows: roomProjects(parts, lies), filter: null, shown: null, opens: () => false, onFilter: null, onFiles: () => undefined };
}

/**
 * 개요, a bot room's right side while no thread or session is open there (PRD Hide Bot 2 D-28, D-47, B21, B50, B51;
 * mission-134, drawing `2MhprVVwTe`): its head with `⚙` (the bot's settings) and `▯|`, which folds the whole panel so
 * the room's list takes the room; then the bot's `최근 7일` line, its projects one row each, its automations, its external
 * connections, its missions with the ended ones behind `› 끝남 n`, and its files. Every part stands whether it lists
 * anything or not, its name after its kind's icon, and says one quiet line while it has nothing (operator 2026-12-06).
 */
export function GlancePanel({ week, projects, start = null, automations, connections = null, glance, threadLabel, settings = null, onMission, onFile, onFold }: {
  /** The `최근 7일` line (`BotWeekLine`). */
  week: ReactNode;
  projects: GlanceProjects;
  /** What the projects part says while the bot has no start folder: a line and its `시작 폴더 정하기` (`StartFolder`). */
  start?: ReactNode;
  /** The bot's automations (`GlanceAutomations`), drawn whether it has any or not. */
  automations: ReactNode;
  /** The bot's external connections (`GlanceConnections`), drawn right under its automations (mission-133). */
  connections?: ReactNode;
  glance: BotGlance;
  /** A thread as a row names it, `#9 1.3.1 릴리스 준비됐어?`. */
  threadLabel: (thread: number) => string;
  /** `⚙`: the press that stands the bot's settings at the right; null on a core before many bots. */
  settings?: (() => void) | null;
  /** A mission row: its Conductor's card, whose thread opens with that tab in front and the map beside it (B50). */
  onMission: (conductor: DeskJob, mission: string) => void;
  onFile: (file: DeskGlanceFile) => void;
  onFold: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const { missions, files, names } = glance;
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("desk.glance.title")} data-desk-glance="true">
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-lg pr-xs">
        <h2 className="min-w-0 flex-1 truncate text-caption font-semibold text-foreground">{t("desk.glance.title")}</h2>
        {settings ? (
          <Hint label={t("deskBots.menu.settings")}>
            <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("deskBots.menu.settings")} data-desk-glance-settings="true" onClick={settings}><SettingsIcon /></Button>
          </Hint>
        ) : null}
        <Hint label={t("desk.glance.fold")}>
          <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("desk.glance.fold")} data-desk-glance-fold="true" onClick={onFold}><PanelRightIcon /></Button>
        </Hint>
      </div>
      <div className="flex min-h-0 flex-1 flex-col gap-xl overflow-y-auto p-lg">
        {/* The week line's row lights past its words, which stand on the parts' names. */}
        <div className="-mx-xs">{week}</div>
        <Part head={<PartHead icon={<FolderIcon />} label={projects.rows.length > 0 ? <CountedName phrase={(options) => t("desk.glance.projects", options)} count={projects.rows.length} /> : t("desk.glance.projectsNone")} />} label={projects.rows.length > 0 ? t("desk.glance.projects", { count: projects.rows.length }) : t("desk.glance.projectsNone")} kind="projects">
          {projects.rows.map((row) => <ProjectRow key={row.project?.id ?? NO_PROJECT_ROW} row={row} projects={projects} />)}
          {start}
        </Part>
        {automations}
        {connections}
        <Part head={<PartHead icon={<KindIcon kind="mission" />} label={missions.length > 0 ? <CountedName phrase={(options) => t("desk.glance.missions", options)} count={missions.length} /> : t("desk.glance.missionsNone")} />} label={missions.length > 0 ? t("desk.glance.missions", { count: missions.length }) : t("desk.glance.missionsNone")} kind="missions">
          {missions.length === 0 ? <GlanceEmpty data-desk-glance-missions-empty="true">{t("desk.glance.missionsEmpty")}</GlanceEmpty> : null}
          <Folded rows={missions} ended={(card) => MISSION_ENDED.has(card.mission!.status)} more={(count) => t("desk.glance.ended", { count })} data="missions">
            {(card) => <MissionRow key={card.mission!.id} card={card} thread={card.thread == null ? null : threadLabel(card.thread)} onOpen={(mission) => onMission(card, mission)} />}
          </Folded>
        </Part>
        <Part head={<PartHead icon={<FileIcon />} label={files.length > 0 ? <CountedName phrase={(options) => t("desk.glance.files", options)} count={files.length} /> : t("desk.glance.filesNone")} />} label={files.length > 0 ? t("desk.glance.files", { count: files.length }) : t("desk.glance.filesNone")} kind="files">
          {files.length === 0 ? <GlanceEmpty data-desk-glance-files-empty="true">{t("desk.glance.filesEmpty")}</GlanceEmpty> : null}
          <Capped rows={files} cap={GLANCE_FILE_ROWS} data="files">
            {(file) => <FileRow key={`${file.device_id}:${file.checkout}:${file.id}`} file={file} names={names} onFile={onFile} />}
          </Capped>
        </Part>
      </div>
    </section>
  );
}

/** `프로젝트 없음`'s row: no project's id is this. */
const NO_PROJECT_ROW = "";

/** One of 개요's parts, apart from the next by space alone (Doop `YGr_N3Z_iL` A), with its name over it where it has one. */
function Part({ head = null, label, kind, children }: { head?: ReactNode; label?: string; kind: string; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col" aria-label={label} data-desk-glance-part={kind}>
      {head}
      {children}
    </section>
  );
}

/**
 * A part's name (operator 2026-12-06, Doop `YGr_N3Z_iL` A): its kind's icon once, here and on none of its rows, then the
 * name in the body's ink; `end` stands at its right (`＋ 새 자동화`, `＋ 연결하기`).
 */
export function PartHead({ icon, label, end = null }: { icon: ReactNode; label: ReactNode; end?: ReactNode }) {
  return (
    <h3 className="flex min-w-0 items-center gap-sm pb-xs text-subhead font-semibold text-foreground" data-desk-glance-head="true">
      <GlanceSlot className="text-muted-foreground [&_svg]:size-(--size-icon)">{icon}</GlanceSlot>
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {end}
    </h3>
  );
}

/**
 * The column a part's name holds its icon in: a row under it leaves it empty or puts its own state there (a mission's
 * dot, a file's kind), so the row's words stand on the name's.
 */
export function GlanceSlot({ className, children = null }: { className?: string; children?: ReactNode }) {
  return <span className={cn("flex w-(--size-icon) shrink-0 items-center justify-center", className)} data-desk-glance-slot={children ? "true" : undefined}>{children}</span>;
}

/** What a part says while it lists nothing (`정해진 시간마다 이 봇에게 일을 맡겨요`): one quiet line, its words on the name's. */
export function GlanceEmpty({ children, ...data }: { children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <p className="flex min-w-0 items-start gap-sm text-body text-muted-foreground" {...data}>
      <GlanceSlot />
      <span className="min-w-0">{children}</span>
    </p>
  );
}

/** A row of 개요: it lights a little past the part's name on both sides, its slot under the name's icon. */
export const GLANCE_ROW = "-mx-sm w-auto gap-sm px-sm";

/** Where the count stands in a phrase, never a character of the words. */
const COUNT_AT = "\uE000";

/**
 * `미션 2` with its count dim: the phrase is said once with a mark in the count's place, so each language keeps its own
 * order and words, and the count is drawn there.
 */
export function CountedName({ phrase, count }: { phrase: (options: { count: number; replace: { count: string } }) => string; count: number }) {
  const [before, after = ""] = phrase({ count, replace: { count: COUNT_AT } }).split(COUNT_AT);
  return (
    <>
      {before}
      <span className="font-normal tabular-nums text-muted-foreground" data-desk-glance-count={count}>{count}</span>
      {after}
    </>
  );
}

/**
 * One project's row (decision 2): its name, `시작 폴더` on the bot's start folder, its thread count and `📁 파일`, which
 * lists its folder in the Explorer of the room's own desk and is off for a project gone from Hide, whose name is
 * dimmed. The row's press shows its threads alone in the room and pressed again every thread (the core's filter).
 */
function ProjectRow({ row, projects }: { row: RoomProject; projects: GlanceProjects }) {
  const { t } = useInterfaceTranslation();
  const { project, start, count } = row;
  const { filter, shown, opens, onFilter, onFiles } = projects;
  const id = project?.id ?? NO_PROJECT_ROW;
  const label = project?.label ?? t("deskBots.filter.none");
  const gone = project?.gone ?? false;
  const own: DeskBotFilter = project ? { kind: "project", id: project.id } : { kind: "no_project" };
  const selected = filter !== null && (filter.kind === "no_project" ? project === null : project?.id === filter.id);
  const press = onFilter ? () => onFilter(selected ? null : own) : null;
  return (
    <div className={cn("relative flex h-(--size-control) items-center rounded-sm text-body", GLANCE_ROW, selected ? "bg-selected shadow-[inset_var(--size-selected-edge)_0_0_var(--primary)]" : press && "hover:bg-accent")} data-desk-glance-project={id || "none"} data-desk-glance-project-selected={selected ? "true" : undefined} data-desk-glance-project-gone={gone ? "true" : undefined}>
      {press ? <RowOverlayButton aria-label={t("deskBots.project.filter", { name: label })} aria-pressed={selected} hover={false} className="rounded-sm" data-desk-glance-project-filter={id || "none"} onClick={press} /> : null}
      <GlanceSlot />
      <span className={cn("pointer-events-none relative flex min-w-0 flex-1 items-center gap-xs", project ? "font-semibold text-foreground" : "text-muted-foreground", gone && "text-muted-foreground opacity-(--opacity-dimmed)")}>
        <span className="min-w-0 truncate">{label}</span>
        {start ? <Badge variant="outline" className="shrink-0 text-micro font-normal text-muted-foreground" data-desk-glance-project-working="true">{t("desk.glance.working")}</Badge> : null}
      </span>
      <span className="pointer-events-none relative shrink-0 text-caption tabular-nums text-muted-foreground">{t("desk.glance.threads", { count })}</span>
      {project ? <FilesButton labelled open={shown === project.id} disabled={!opens(project.id)} className="pointer-events-auto relative shrink-0" data-desk-glance-project-files={project.id} onClick={() => onFiles(project.id)} /> : null}
    </div>
  );
}

/** A part's rows still under way, then the ended ones behind `› 끝남 n`, which a press opens in place. */
export function Folded<Row>({ rows, ended, more, data, children }: { rows: readonly Row[]; ended: (row: Row) => boolean; more: (count: number) => string; data: string; children: (row: Row) => ReactNode }) {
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
    <RowButton className={cn(GLANCE_ROW, "py-xxs text-caption text-muted-foreground")} aria-expanded={open} data-desk-glance-more={data} onClick={onToggle}>
      <GlanceSlot><Chevron aria-hidden="true" className="size-(--size-icon-sm)" /></GlanceSlot>
      {label}
    </RowButton>
  );
}

/**
 * A mission the bot's thread started (B50, Doop ⑬): a plain row, the whole row opening its map, the thread it came
 * from at its end.
 */
function MissionRow({ card, thread, onOpen }: { card: DeskJob; thread: string | null; onOpen: (mission: string) => void }) {
  const mission = card.mission!;
  return (
    <RowButton className={cn(GLANCE_ROW, "items-start py-xs")} aria-label={mission.title} data-desk-glance-mission={mission.id} onClick={() => onOpen(mission.id)}>
      <MissionRowFace mission={mission} end={thread ? <span className="max-w-[45%] shrink-0 truncate text-caption text-muted-foreground" data-desk-glance-thread={thread}>{thread}</span> : null} />
    </RowButton>
  );
}

/** The first `cap` rows, the rest behind `› n개 더`, which opens them in place. */
function Capped<Row>({ rows, cap, data, children }: { rows: readonly Row[]; cap: number; data: string; children: (row: Row) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const folded = rows.length - cap;
  return (
    <>
      {(open ? rows : rows.slice(0, cap)).map(children)}
      {folded > 0 ? <MoreLine label={t("desk.glance.more", { count: folded })} open={open} onToggle={() => setOpen(!open)} data={data} /> : null}
    </>
  );
}

/** A file: its mark and name, the session that opened it and when, and its tile on hover (B51). */
function FileRow({ file, names, onFile }: { file: DeskGlanceFile; names: ReadonlyMap<string, string>; onFile: (file: DeskGlanceFile) => void }) {
  const by = file.pane_id === null ? null : (names.get(file.pane_id) ?? null);
  return (
    <Hint label={file.label} side="left" content={<PreviewTile file={tileOf(file)} />}>
      <RowButton className={cn(GLANCE_ROW, "text-body")} data-desk-glance-file={file.id} data-desk-glance-unseen={file.seen ? undefined : "true"} onClick={() => onFile(file)}>
        <GlanceSlot><ViewMark output={file} /></GlanceSlot>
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
