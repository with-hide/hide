import { ChevronDownIcon, ChevronLeftIcon, FilesIcon, PanelRightIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { DividerGrip } from "../../LaneDivider";
import { holdShellDrag } from "../../shellDrag";
import { noteShellLayer } from "../../browserViews";
import { DESK_WIDTHS, roomWidths } from "../../deskRoom";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";
import type { ComposerTray } from "../../deskComposer";
import { BotFace, HideBotFace } from "../bot-mark";
import type { FilterChoices } from "../../deskBots";
import type { DeskBot, DeskBotFilter } from "../../snapshot";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { StatusMark } from "../status-mark";
import { FileDropZone } from "./file-drop";

/** One arrow key on a focused edge moves it this many pixels, as the lane's divider does. */
const EDGE_STEP = 32;

/**
 * The room's head (PRD hide-bot-threads B4, B9; Hide Bot 2 B7, B11; drawing ①): the bot's face and name, the agent
 * and model a new post goes to, and at the right the threads at work and the threads that ask, each a press that
 * opens the next of them oldest first (a count of zero is not drawn), then the project filter. 한눈에's unfold stands
 * at the end while it is folded and nothing is open at the right. Leaving is the bot's tile in the sidebar and the
 * recent-tab chord (operator decision 2026-11-27).
 */
export function DeskChatHead({ bot = null, agent = null, model = null, counts = { asking: 0, active: 0 }, filter = null, onActive, onAsking, onGlance = null }: {
  /** The bot whose room this is; null on a core before many bots, whose one room is Hide Bot's. */
  bot?: DeskBot | null;
  /** The agent a new post goes to; null while none is chosen. */
  agent?: string | null;
  /** Its model, as its menu names it; null while it reads as the agent's default. */
  model?: string | null;
  /** The room's project filter (B11): the one picked, what the room's threads went to, and the press that picks one. */
  filter?: { value: DeskBotFilter | null; choices: FilterChoices; onChange: (filter: DeskBotFilter | null) => void } | null;
  counts?: { asking: number; active: number };
  onActive?: () => void;
  onAsking?: () => void;
  /** 한눈에 is folded with nothing at the right: this unfolds it. */
  onGlance?: (() => void) | null;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      <span className="flex min-w-0 flex-1 items-center gap-sm" data-desk-head-bot={bot?.id}>
        {bot ? <BotFace bot={bot} size="row" /> : <HideBotFace className="size-(--size-agent-badge-compact)" />}
        <span className="min-w-0 max-w-(--size-desk-head-name) shrink-0 truncate text-title font-semibold text-foreground">{bot?.name ?? t("desk.name")}</span>
        <span className="min-w-0 truncate text-body text-subtle-foreground" data-desk-head-agent={agent ?? "none"}>{t("desk.head.newPosts", { agent: agent ? [agent, model].filter(Boolean).join(" · ") : t("desk.head.noAgent") })}</span>
      </span>
      {counts.active > 0 ? (
        <Hint label={t("desk.head.activeHint")}>
          <Button variant="ghost" size="sm" className="h-(--size-control-compact) gap-xs rounded-full bg-status-working/10 px-sm text-caption text-status-working hover:bg-status-working/15" data-desk-head-active={counts.active} onClick={onActive}>
            <StatusMark mark="going" />{t("desk.head.active", { count: counts.active })}
          </Button>
        </Hint>
      ) : null}
      {counts.asking > 0 ? (
        <Hint label={t("desk.head.askingHint")}>
          <Button variant="ghost" size="sm" className="h-(--size-control-compact) gap-xs rounded-full bg-warning/10 px-sm text-caption text-warning hover:bg-warning/15" data-desk-head-asking={counts.asking} onClick={onAsking}>
            <StatusMark mark="turn" />{t("desk.head.asking", { count: counts.asking })}
          </Button>
        </Hint>
      ) : null}
      {filter ? <ProjectFilter {...filter} /> : null}
      {onGlance ? (
        <Hint label={t("desk.glance.unfold")}>
          <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("desk.glance.unfold")} data-desk-glance-unfold="true" onClick={onGlance}><PanelRightIcon /></Button>
        </Hint>
      ) : null}
    </>
  );
}

/**
 * `모든 프로젝트 ⌄` (B11): the room's threads by the project they went to, each with how many, and the ones that went
 * to none; the pick is the core's, kept per bot.
 */
function ProjectFilter({ value, choices, onChange }: { value: DeskBotFilter | null; choices: FilterChoices; onChange: (filter: DeskBotFilter | null) => void }) {
  const { t } = useInterfaceTranslation();
  const picked = value === null ? "all" : value.kind === "no_project" ? "none" : `project:${value.id}`;
  const name = value === null ? t("deskBots.filter.all") : value.kind === "no_project" ? t("deskBots.filter.none") : (choices.projects.find((one) => one.id === value.id)?.label ?? t("deskBots.filter.all"));
  const pick = (id: string) => onChange(id === "all" ? null : id === "none" ? { kind: "no_project" } : { kind: "project", id: id.slice("project:".length) });
  const count = (n: number) => <span className="ml-auto pl-md text-caption tabular-nums text-muted-foreground">{n}</span>;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm" aria-label={t("deskBots.filter.label")} data-desk-head-filter={picked} className="h-(--size-control-compact) max-w-(--size-desk-head-name) gap-xxs px-sm text-caption font-normal">
          <span className="min-w-0 truncate">{name}</span>
          <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" aria-label={t("deskBots.filter.label")}>
        <DropdownMenuRadioGroup value={picked} onValueChange={pick}>
          <DropdownMenuRadioItem value="all" data-desk-filter-choice="all">{t("deskBots.filter.all")}{count(choices.all)}</DropdownMenuRadioItem>
          {choices.projects.length > 0 ? <DropdownMenuSeparator /> : null}
          {choices.projects.map((project) => <DropdownMenuRadioItem key={project.id} value={`project:${project.id}`} data-desk-filter-choice={project.id}><span className="min-w-0 truncate">{project.label}</span>{count(project.count)}</DropdownMenuRadioItem>)}
          <DropdownMenuSeparator />
          <DropdownMenuRadioItem value="none" data-desk-filter-choice="none">{t("deskBots.filter.none")}{count(choices.none)}</DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** Desk's chat column: its head, the conversation, and the composer at the foot, all one place to drop files into the composer. `scrollRef` is the conversation's scroller. */
export function DeskChatColumn({ head, children, composer, tray = null, dragging = false, scrollRef }: { head: ReactNode; children: ReactNode; composer: ReactNode; /** The box's files: a file dropped anywhere on the column attaches there (Doop L). */ tray?: ComposerTray | null; /** A drag of files in progress, for review. */ dragging?: boolean; scrollRef?: Ref<HTMLDivElement> }) {
  return (
    <FileDropZone tray={tray} dragging={dragging} className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-chat-drop="true">
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md text-caption" data-desk-chat-head="true">{head}</div>
      <div ref={scrollRef} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto" data-desk-chat-scroll="true">{children}</div>
      <div className="mx-auto w-full max-w-(--size-editor-measure) shrink-0 px-lg pb-md pt-xs">{composer}</div>
    </FileDropZone>
  );
}

/**
 * One of the room's two drag edges (PRD desk-2-ui D-06, B22): the tab
 * panel's left edge sets the view width, the edge between Desk's desk and
 * the session panel sets the session width. Both widen leftwards. Nothing at
 * rest; on hover, keyboard focus and while dragging the lane divider's grip.
 * A drag moves a guide and lands once on release (`onLand`, one event); a
 * focused edge moves the guide one step per arrow key and lands once on key
 * up, never per key repeat, since each landing resends Desk's section.
 */
function DeskEdge({ label, kind, right, width, min, max, onLand, onGuide }: { label: string; kind: "view" | "session"; right: number; width: number; min: number; max: number; onLand: (width: number) => void; onGuide: (right: number | null) => void }) {
  const clamp = (value: number) => Math.round(Math.max(min, Math.min(max, value)));
  // The width the arrow keys moved to while held, landed on key up.
  const stepped = useRef<number | null>(null);
  const drag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    const start = event.clientX;
    const at = (next: PointerEvent) => clamp(width + start - next.clientX);
    const move = (next: PointerEvent) => onGuide(right + at(next));
    const release = holdShellDrag("col-resize");
    const end = () => {
      release();
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", end);
      target.removeEventListener("lostpointercapture", end);
      if (target.hasPointerCapture(event.pointerId)) target.releasePointerCapture(event.pointerId);
      onGuide(null);
    };
    const up = (next: PointerEvent) => {
      end();
      const landed = at(next);
      if (landed !== width) onLand(landed);
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", end);
    target.addEventListener("lostpointercapture", end);
  };
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      data-desk-edge={kind}
      className="group absolute inset-y-0 z-30 flex w-sm cursor-col-resize justify-center outline-none"
      style={{ right: right + width - EDGE_HALF }}
      onPointerDown={drag}
      onKeyDown={(event) => {
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        event.preventDefault();
        const next = clamp((stepped.current ?? width) + (event.key === "ArrowLeft" ? EDGE_STEP : -EDGE_STEP));
        stepped.current = next;
        onGuide(right + next);
      }}
      onKeyUp={(event) => {
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        const next = stepped.current;
        stepped.current = null;
        onGuide(null);
        if (next !== null && next !== width) onLand(next);
      }}
      onBlur={() => {
        if (stepped.current === null) return;
        stepped.current = null;
        onGuide(null);
      }}
    >
      <DividerGrip className="opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100" />
    </div>
  );
}

/** Half an edge's width, so the edge straddles the line it moves. */
const EDGE_HALF = 4;

/** The room's width, measured as the window draws it. */
function useRoomWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ width: 0, reach: 0 });
  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    const measure = () => {
      const rect = node.getBoundingClientRect();
      const next = { width: Math.floor(rect.width), reach: Math.max(0, Math.floor(rect.left)) };
      setBox((was) => (was.width === next.width && was.reach === next.reach ? was : next));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    // The sidebar folding moves the room's left edge as well as its width.
    if (node.parentElement) observer.observe(node.parentElement);
    return () => observer.disconnect();
  }, []);
  return [ref, box.width, box.reach] as const;
}

/**
 * Desk's room (PRD desk-2-ui D-01, D-05, D-06, D-12, B1, B2, B17, B22-B24;
 * PRD desk-own-desk D-05, B16): Desk's chat in the middle, the session open
 * beside it, or 한눈에 while none is, docked at the right (the chat narrows by its width, keeping its
 * own floor, under which the session floats over it), and Desk's own desk
 * floating at the session's left edge, or at the window's right edge with no
 * session, with its left corners rounded and its shadow; while it shows, the
 * chat and the sidebar dim and a press there hides it. The two edges drag
 * the desk's and the session's widths.
 */
export function DeskRoom({ chat, session = null, glance = false, panel = null, expanded = false, widths, opener = null, openerChord = null, onOpener, onDim, onWidth }: {
  chat: ReactNode;
  /** What stands at the right: the session beside Desk, or 한눈에 while none is open (`glance`), at the session's width. */
  session?: ReactNode;
  glance?: boolean;
  panel?: ReactNode;
  /** The desk covers Desk's chat whole (`⤢`, PRD desk-own-desk B40). */
  expanded?: boolean;
  /** The widths the core keeps; null until the operator drags one. */
  widths: { view_width: number | null; session_width: number | null };
  /** Desk's desk is folded and holds this many tabs: `‹ 뷰 n` stands where it opens (`deskOpener`). */
  opener?: number | null;
  openerChord?: string | null;
  onOpener?: () => void;
  onDim: () => void;
  onWidth: (panel: "view_width" | "session_width", width: number) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [room, available, reach] = useRoomWidth();
  const [guide, setGuide] = useState<number | null>(null);
  const placed = roomWidths(available, reach, widths, session !== null);
  // The desk moves without changing size when the session beside it opens,
  // closes or changes width, which no resize of a page's slot reports: each
  // render of the room places the desk's pages again, at most once a frame,
  // and the host is sent nothing when a page's rectangle did not move.
  useLayoutEffect(() => noteShellLayer());
  const state = panel !== null ? "panel" : session !== null ? (glance ? "glance" : "session") : "closed";
  return (
    <div ref={room} className="relative flex min-h-0 min-w-0 flex-1" data-desk-room={state}>
      <main className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-chat-column="true">{chat}</main>
      {session !== null ? (
        <aside
          aria-label={glance ? t("desk.glance.title") : t("desk.room.session")}
          className={cn("z-20 flex min-h-0 flex-col border-l border-border bg-background", placed.sessionFloats ? "absolute inset-y-0 right-0 shadow-overlay" : "relative shrink-0")}
          style={{ width: placed.session }}
          data-desk-session-panel={placed.sessionFloats ? "over" : "docked"}
        >
          {session}
        </aside>
      ) : null}
      {panel !== null ? (
        <>
          {/* The dim covers Desk's chat and the sidebar; the session panel stands above it, bright and usable (B17). */}
          <div aria-hidden="true" className="fixed inset-0 z-10 bg-scrim" data-desk-dim="true" onPointerDown={(event) => { event.preventDefault(); onDim(); }} />
          {/* Flush with the room's top and foot, so its tab strip lines up with Desk's head and the session's `‹ 한눈에` line. */}
          <section
            aria-label={t("desk.room.tabs")}
            className="absolute inset-y-0 z-20 flex min-h-0 min-w-0 overflow-hidden border-l border-border bg-background shadow-overlay"
            style={placed.panelCovers || expanded ? { left: 0, right: placed.session } : { right: placed.session, width: placed.view }}
            data-desk-tab-panel={session !== null ? "beside_session" : "window_edge"}
            data-desk-expanded={expanded ? "true" : undefined}
          >
            {panel}
          </section>
          {placed.panelCovers || expanded ? null : <DeskEdge kind="view" label={t("desk.room.viewWidth")} right={placed.session} width={placed.view} min={DESK_WIDTHS.viewMin} max={Math.max(DESK_WIDTHS.viewMin, placed.viewMax)} onGuide={setGuide} onLand={(width) => onWidth("view_width", width)} />}
        </>
      ) : null}
      {opener !== null && panel === null ? (
        // On the right side's left edge, where Desk's desk opens: the window's right edge with that side folded.
        <div className="pointer-events-none absolute inset-y-0 z-30 flex items-center" style={{ right: placed.session }} data-desk-opener={opener}>
          <Hint label={t("desk.glance.openerHint")} shortcut={openerChord ?? undefined} side="left">
            <Button variant="outline" size="sm" className="pointer-events-auto h-auto gap-xxs rounded-r-none border-r-0 bg-popover px-xxs py-sm text-caption font-normal text-subtle-foreground shadow-raised [text-orientation:upright] [writing-mode:vertical-rl]" aria-label={t("desk.glance.opener", { count: opener })} data-desk-opener-button="true" onClick={onOpener}>
              <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-sm)" />
              <FilesIcon aria-hidden="true" className="size-(--size-icon-sm)" />
              {/* Each word stands on its own line of the upright column, so a space takes no line of its own. */}
              {t("desk.glance.opener", { count: opener }).split(" ").map((word, at) => <span key={at}>{word}</span>)}
            </Button>
          </Hint>
        </div>
      ) : null}
      {session !== null ? <DeskEdge kind="session" label={t("desk.room.sessionWidth")} right={0} width={placed.session} min={DESK_WIDTHS.sessionMin} max={Math.max(DESK_WIDTHS.sessionMin, available - (panel !== null ? DESK_WIDTHS.viewMin : DESK_WIDTHS.chatMin))} onGuide={setGuide} onLand={(width) => onWidth("session_width", width)} /> : null}
      {guide !== null ? (
        <div className="pointer-events-none absolute inset-y-0 z-40 flex w-sm justify-center" style={{ right: guide - EDGE_HALF }} data-desk-guide="true">
          <DividerGrip />
        </div>
      ) : null}
    </div>
  );
}
