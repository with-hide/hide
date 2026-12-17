import { ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, FileIcon, FolderIcon, PanelRightIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode, type Ref } from "react";
import type { DeskJob } from "../../desk";
import { roomProjects, startedBy, type RoomProject } from "../../deskBots";
import { oneRowPerShown } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskBotFilter, DeskBotPart, DeskGlance, DeskGlanceFile } from "../../snapshot";
import { Elapsed } from "../elapsed";
import { Button } from "../ui/button";
import { Badge } from "../ui/badge";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { UnseenMark } from "./desk-job-card";
import { FilesButton } from "./desk-session";
import { ViewMark } from "./output-shelf";
import { PreviewTile, tileOf } from "./preview-tile";

/** The files 개요 shows before `› n개 더` (PRD Hide Bot 2 D-47, B51; operator 2026-12-04). */
export const GLANCE_FILE_ROWS = 3;

export type BotGlance = { files: DeskGlanceFile[]; names: ReadonlyMap<string, string> };

/** What 개요 gathers of bot `bot` besides its threads: the files it and its sessions opened, and the names of the sessions that opened them. */
export function botGlance(glance: Pick<DeskGlance, "files">, cards: readonly DeskJob[], bot: string): BotGlance {
  // The core keeps a file once per thread that opened it, for each thread's chips; the room lists it once.
  const files = oneRowPerShown(glance.files.filter((file) => startedBy(file) === bot));
  // A file names the session that opened it.
  const names = new Map(cards.flatMap((card) => (card.pane_id ? [[card.pane_id, card.title] as const] : [])));
  return { files, names };
}

/**
 * 개요's projects (mission-134 decision 2): one row each (`roomProjects`), the project whose folder the Explorer lists
 * now, which projects have a folder to open, and the presses; `onOpen` is null on a core before many bots, which keeps
 * no project filter.
 */
export type GlanceProjects = {
  rows: readonly RoomProject[];
  shown: string | null;
  opens: (project: string) => boolean;
  /** A row pressed: `모든 스레드` with that project picked (contract B20). */
  onOpen: ((filter: DeskBotFilter) => void) | null;
  onFiles: (project: string) => void;
};

/** 개요's projects drawn with nothing to press, for a scene that shows the room without a core: the parts a core would send. */
export function sceneProjects(parts: readonly DeskBotPart[] = []): GlanceProjects {
  return { rows: roomProjects(parts, []), shown: null, opens: () => false, onOpen: null, onFiles: () => undefined };
}

/**
 * 개요, a bot room's right side while no thread or session is open there (PRD Hide Bot 2 D-28, D-47; contract B19,
 * drawings 01, 09, 11): its head with `▯|`, which folds the whole panel so the conversation takes the room (the bot's
 * `⚙` is the room head's, operator 2026-12-13); then what goes on now, its threads in 내 차례, 읽을 것 and 작업 중 (`now`),
 * the lines that open `모든 스레드` and `외부 대화` (`lines`), its automations, its projects one row each, its files and its
 * `최근 7일` line. A group, the `모든 스레드` line and the files stand only once they hold something; `외부 대화`, the
 * automations and the projects, which offer something to start, always do.
 */
export function GlancePanel({ now = null, lines = null, automations, projects, start = null, glance, conversation = null, week, top = 0, onFile, onFold }: {
  now?: ReactNode;
  lines?: ReactNode;
  /** The bot's automations (`GlanceAutomations`), drawn whether it has any or not. */
  automations: ReactNode;
  projects: GlanceProjects;
  /** What the projects part says while the bot has no start folder: a line and its `시작 폴더 정하기` (`StartFolder`). */
  start?: ReactNode;
  glance: BotGlance;
  /** The bot's lasting conversation, by its inner number, which no row says. */
  conversation?: number | null;
  /** The `최근 7일` line (`BotWeekLine`). */
  week: ReactNode;
  /** Moves with each press that asks for 개요's top. */
  top?: number;
  onFile: (file: DeskGlanceFile) => void;
  onFold: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const { files, names } = glance;
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [top]);
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("desk.glance.title")} data-desk-glance="true">
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-lg pr-xs">
        <h2 className="min-w-0 flex-1 truncate text-caption font-semibold text-foreground">{t("desk.glance.title")}</h2>
        <GlanceFold onFold={onFold} />
      </div>
      <div ref={scroller} className="flex min-h-0 flex-1 flex-col gap-xl overflow-y-auto p-lg" data-desk-glance-scroll="true">
        {now}
        {lines ? <div className="flex min-w-0 flex-col" data-desk-glance-lines="true">{lines}</div> : null}
        {automations}
        <Part head={<PartHead icon={<FolderIcon />} label={projects.rows.length > 0 ? <CountedName phrase={(options) => t("desk.glance.projects", options)} count={projects.rows.length} /> : t("desk.glance.projectsNone")} />} label={projects.rows.length > 0 ? t("desk.glance.projects", { count: projects.rows.length }) : t("desk.glance.projectsNone")} kind="projects">
          {projects.rows.map((row) => <ProjectRow key={row.project.id} row={row} projects={projects} />)}
          {start}
        </Part>
        {files.length > 0 ? (
          <Part head={<PartHead icon={<FileIcon />} label={<CountedName phrase={(options) => t("desk.glance.files", options)} count={files.length} />} />} label={t("desk.glance.files", { count: files.length })} kind="files">
            <Capped rows={files} cap={GLANCE_FILE_ROWS} data="files">
              {(file) => <FileRow key={`${file.device_id}:${file.checkout}:${file.id}`} file={file} names={names} conversation={conversation} onFile={onFile} />}
            </Capped>
          </Part>
        ) : null}
        {/* The week line's row lights past its words, which stand on the parts' names. */}
        {week ? <div className="-mx-xs">{week}</div> : null}
      </div>
    </section>
  );
}

/** `▯|`, which folds the room's whole right side. */
function GlanceFold({ onFold }: { onFold: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("desk.glance.fold")}>
      <Button variant="ghost" size="icon-sm" className="shrink-0 text-subtle-foreground" aria-label={t("desk.glance.fold")} data-desk-glance-fold="true" onClick={onFold}><PanelRightIcon /></Button>
    </Hint>
  );
}

/** A line of 개요 that opens a page of it: its name, how many it holds (none said for none), and the way on. */
export function GlanceLine({ label, count, note = null, onOpen, ...data }: { label: string; count: number | null; /** What it has to say besides (`새 답`). */ note?: string | null; onOpen: () => void } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <RowButton className={cn(GLANCE_ROW, "h-(--size-control) gap-sm py-none text-caption")} onClick={onOpen} {...data}>
      <span className="truncate text-subtle-foreground">{label}</span>
      <span className="min-w-0 flex-1 tabular-nums text-muted-foreground" data-desk-glance-line-count={count ?? undefined}>{count}{note ? <span className="text-subtle-foreground" data-desk-glance-line-note="true">{count === null ? null : " · "}{note}</span> : null}</span>
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
    </RowButton>
  );
}

/** A group of threads under its name, quiet over its rows, with how many it holds or what stands in that place (`end`). */
export function GlanceGroup({ name, count = null, end = null, label, children, ...data }: { name: ReactNode; count?: number | string | null; end?: ReactNode; label: string; children?: ReactNode } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <section className="flex min-w-0 flex-col" aria-label={label} {...data}>
      <h3 className="flex min-w-0 items-center gap-sm pb-xs text-caption text-muted-foreground">
        <span className="min-w-0 flex-1 truncate">{name}</span>
        {end ?? (count === null ? null : <span className="shrink-0 tabular-nums" data-desk-glance-group-count={count}>{count}</span>)}
      </h3>
      {children}
    </section>
  );
}

/** A page of 개요 in its place: `‹ 개요 › <title>` with `▯|`, then what it lists, scrolled on its own. */
export function GlancePageFrame({ title, onBack, onFold, head = null, scrollRef, onScroll, children, ...data }: { title: string; onBack: () => void; onFold: () => void; /** What stays over the list as it scrolls. */ head?: ReactNode; scrollRef?: Ref<HTMLDivElement>; onScroll?: () => void; children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={title} {...data}>
      <GlanceCrumb title={title} onBack={onBack} onFold={onFold} />
      {head}
      <div ref={scrollRef} onScroll={onScroll} className="flex min-h-0 flex-1 flex-col gap-xl overflow-y-auto p-lg" data-desk-glance-page-scroll="true">{children}</div>
    </section>
  );
}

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
 * dimmed. The row's press opens `모든 스레드` with the project picked (contract B20).
 */
function ProjectRow({ row, projects }: { row: RoomProject; projects: GlanceProjects }) {
  const { t } = useInterfaceTranslation();
  const { project, start, count } = row;
  const { shown, opens, onOpen, onFiles } = projects;
  const { id, label, gone = false } = project;
  return (
    <div className={cn("relative flex h-(--size-control) items-center rounded-sm text-body", GLANCE_ROW, onOpen && "hover:bg-accent")} data-desk-glance-project={id} data-desk-glance-project-gone={gone ? "true" : undefined}>
      {onOpen ? <RowOverlayButton aria-label={t("deskBots.project.filter", { name: label })} hover={false} className="rounded-sm" data-desk-glance-project-filter={id} onClick={() => onOpen({ kind: "project", id })} /> : null}
      <GlanceSlot />
      <span className={cn("pointer-events-none relative flex min-w-0 flex-1 items-center gap-xs font-semibold text-foreground", gone && "text-muted-foreground opacity-(--opacity-dimmed)")}>
        <span className="min-w-0 truncate">{label}</span>
        {start ? <Badge variant="outline" className="shrink-0 text-micro font-normal text-muted-foreground" data-desk-glance-project-working="true">{t("desk.glance.working")}</Badge> : null}
      </span>
      <span className="pointer-events-none relative shrink-0 text-caption tabular-nums text-muted-foreground">{t("desk.glance.threads", { count })}</span>
      <FilesButton labelled open={shown === id} disabled={!opens(id)} className="pointer-events-auto relative shrink-0" data-desk-glance-project-files={id} onClick={() => onFiles(id)} />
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
export function MoreLine({ label, open, onToggle, data }: { label: string; open: boolean; onToggle: () => void; data: string }) {
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <RowButton className={cn(GLANCE_ROW, "py-xxs text-caption text-muted-foreground")} aria-expanded={open} data-desk-glance-more={data} onClick={onToggle}>
      <GlanceSlot><Chevron aria-hidden="true" className="size-(--size-icon-sm)" /></GlanceSlot>
      {label}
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

/** A file: its mark and name, the session or the thread that opened it and when, and its tile on hover (B51). */
function FileRow({ file, names, conversation, onFile }: { file: DeskGlanceFile; names: ReadonlyMap<string, string>; conversation: number | null; onFile: (file: DeskGlanceFile) => void }) {
  // Its bot's own agent opened it in a thread; one the lasting conversation opened names none, which has no number.
  const by = file.pane_id !== null ? (names.get(file.pane_id) ?? null) : file.thread != null && file.thread !== conversation ? `#${file.thread}` : null;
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
export function GlanceCrumb({ title, lead = null, onBack, onFold = null }: { title: string; lead?: React.ReactNode; onBack: () => void; /** `▯|` at its end, on a page of 개요 itself. */ onFold?: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("desk.glance.back")} className="flex h-(--size-tab-strip) shrink-0 items-center gap-xxs border-b border-border px-xs text-caption text-muted-foreground" data-desk-glance-crumb="true">
      <GlanceBack onBack={onBack} />
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      {lead}
      <span className={cn("min-w-0 truncate text-foreground", onFold && "flex-1 font-semibold")} aria-current="page">{title}</span>
      {onFold ? <GlanceFold onFold={onFold} /> : null}
    </nav>
  );
}

/**
 * `‹ 개요`, the way back to 개요 from what stands in its place: a page of it, the bot settings, an automation (`GlanceCrumb`)
 * and the conversation's desk, at its tab strip's start (operator decision 2026-12-17).
 */
export function GlanceBack({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("desk.glance.back")}>
      <Button variant="ghost" size="sm" className="h-(--size-control-compact) gap-xxs px-xs text-caption font-normal text-subtle-foreground" data-desk-glance-back="true" onClick={onBack}>
        <ChevronLeftIcon aria-hidden="true" />
        {t("desk.glance.title")}
      </Button>
    </Hint>
  );
}
