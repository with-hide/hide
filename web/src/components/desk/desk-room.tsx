import { EllipsisIcon, PanelRightIcon, SettingsIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { DividerGrip } from "../../LaneDivider";
import { holdShellDrag } from "../../shellDrag";
import { noteShellLayer } from "../../browserViews";
import { DESK_WIDTHS, roomWidths } from "../../deskRoom";
import { tokenPx } from "../../tokenPx";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";
import type { ComposerTray } from "../../deskComposer";
import { BotFace, HideBotFace } from "../bot-mark";
import type { DeskBot } from "../../snapshot";
import type { NowPart } from "../../deskNow";
import { NowButton } from "./glance-now";
import { FileDropZone } from "./file-drop";
import { ESCAPE_PLACE } from "../../escapeStops";
import { EntryDropdown, type MenuEntry } from "../entry-menu";

/** One arrow key on a focused edge moves it this many pixels, as the lane's divider does. */
const EDGE_STEP = 32;

/**
 * The room's head (PRD hide-bot-threads B4; Hide Bot 2 B7, B11; drawing ⑪ ①; operator decision 2026-12-10, thread #85):
 * the bot's face and name, and at the
 * right the bot's threads in 내 차례, 읽을 것 and 작업 중 as one pill (`NowButton`), whose press brings 개요 to the
 * right at its top, then `⋯`, the conversation's menu, whose `새 주제로 시작` starts a new topic (mission-163), then `⚙`, the bot's settings, which stands in this head whatever the right shows, 개요 folded or a thread
 * open, pressed while the settings stand at the right, and pressed again closes them (operator 2026-12-13). The agent a
 * new post goes to is the box's agent bar's, and the projects are 개요's. 개요's unfold stands at the end while it is
 * folded and nothing is open at the right. Leaving is the bot's tile in the sidebar and the recent-tab chord (operator
 * decision 2026-11-27).
 */
export function DeskChatHead({ bot = null, now = [], settings = null, onTopic = null, onNow, onGlance = null }: {
  /** The bot whose room this is; null on a core before many bots, whose one room is Hide Bot's. */
  bot?: DeskBot | null;
  /** The groups that hold a thread of the bot, as the core counted them (`nowParts`). */
  now?: readonly NowPart[];
  /** `⚙`: whether the bot's settings stand at the right, and the press that stands or closes them; null on a core before many bots, which keeps no bot settings. */
  settings?: { open: boolean; onToggle: () => void } | null;
  /** `새 주제로 시작` in the conversation's menu; null while the room holds no conversation to start over from. */
  onTopic?: (() => void) | null;
  onNow?: () => void;
  /** 개요 is folded with nothing at the right: this unfolds it. */
  onGlance?: (() => void) | null;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      <span className="flex min-w-0 flex-1 items-center gap-sm" data-desk-head-bot={bot?.id}>
        {bot ? <BotFace bot={bot} size="row" /> : <HideBotFace className="size-(--size-agent-badge-compact)" />}
        <span className="min-w-0 max-w-(--size-desk-head-name) shrink-0 truncate text-title font-semibold text-foreground">{bot?.name ?? t("desk.name")}</span>
      </span>
      <NowButton parts={now} onOpen={onNow} />
      {onTopic ? <RoomMenu onTopic={onTopic} /> : null}
      {settings ? (
        <Hint label={t("deskBots.menu.settings")}>
          <Button variant={settings.open ? "tint" : "ghost"} size="icon-sm" className={cn(!settings.open && "text-subtle-foreground")} aria-label={t("deskBots.menu.settings")} aria-pressed={settings.open} data-desk-head-settings={settings.open ? "open" : "closed"} onClick={settings.onToggle}><SettingsIcon /></Button>
        </Hint>
      ) : null}
      {onGlance ? (
        <Hint label={t("desk.glance.unfold")}>
          <Button variant="ghost" size="icon-sm" className="text-subtle-foreground" aria-label={t("desk.glance.unfold")} data-desk-glance-unfold="true" onClick={onGlance}><PanelRightIcon /></Button>
        </Hint>
      ) : null}
    </>
  );
}

/** The conversation's `⋯` menu in the room's head, the phone's at its size: `새 주제로 시작` (mission-163). */
export function RoomMenu({ onTopic, size = "desktop" }: { onTopic: () => void; size?: "desktop" | "phone" }) {
  const { t } = useInterfaceTranslation();
  const label = t("desk.room.menu");
  const items: MenuEntry<"topic">[] = [{ id: "topic", label: t("desk.topic.title"), unavailable: null }];
  return (
    <EntryDropdown
      label={label}
      hint={label}
      items={items}
      onSelect={onTopic}
      data-desk-room-menu="true"
      trigger={<Button variant="ghost" size={size === "phone" ? "icon" : "icon-sm"} className={cn("text-subtle-foreground", size === "phone" && "size-(--size-touch-target)")} aria-label={label} data-desk-room-more="true"><EllipsisIcon /></Button>}
    />
  );
}

/** Desk's chat column: its head, the conversation, and the composer at the foot, all one place to drop files into the composer. `scrollRef` is the conversation's scroller. */
export function DeskChatColumn({ head, find = null, children, composer, tray = null, dragging = false, scrollRef }: { head: ReactNode; /** The room's find bar, under the head while ⌘F has it open (`DeskFindBar`). */ find?: ReactNode; children: ReactNode; composer: ReactNode; /** The box's files: a file dropped anywhere on the column attaches there (Doop L). */ tray?: ComposerTray | null; /** A drag of files in progress, for review. */ dragging?: boolean; scrollRef?: Ref<HTMLDivElement> }) {
  return (
    <FileDropZone tray={tray} dragging={dragging} className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-chat-drop="true" data-desk-find-scope="room">
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md text-caption" data-desk-chat-head="true">{head}</div>
      {find}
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
 * PRD desk-own-desk D-05, B16; operator decision 2026-12-09, thread #66):
 * Desk's chat in the middle, its right side (a thread, 한눈에, the bot
 * settings or an automation) docked at the right: with 개요 unfolded the side
 * stands in its place at its width, and the chat narrows by it, keeping its
 * own floor, under which the side floats over it; with 개요 folded the chat
 * keeps its line width (`--size-editor-measure`) and the side takes only what
 * is left, floating over the chat at its own width when that is under the
 * side's floor, a drag of its edge wider holding while the side stays open
 * (operator decision 2026-12-17, option B); and the
 * left (`panel`: the desk's tabs or one session, with a tree column or not)
 * floating at the right side's left edge, or at the window's right edge with
 * nothing at the right, with its shadow; while it shows, the chat and the
 * sidebar dim and a press there folds it. The two edges drag the left's and
 * the right side's widths (`view_width`, `session_width`). In a room too
 * narrow for the left's floor beside the side's, a side with a `strip` (a
 * thread's) shrinks to it and the left takes the rest (operator decision
 * 2026-12-09, thread #66, frame 2 좁은 창). The conversation's desk stands as the side, in 개요's place and by its rules,
 * never over the conversation; `⤢` makes it cover the room (`cover`, operator decision 2026-12-17).
 */
export function DeskRoom({ chat, side = null, glance = false, folded = false, panel = null, strip = null, expanded = false, cover = false, widths, onDim, onWidth, onNarrow }: {
  chat: ReactNode;
  /** What stands at the right: a thread, the bot settings or an automation, or 한눈에 (`glance`), at `session_width`. */
  side?: ReactNode;
  glance?: boolean;
  /** 개요 is folded in this room, as the core keeps it: the chat keeps its line width beside whatever opens at the right. */
  folded?: boolean;
  panel?: ReactNode;
  /** What the side shrinks to while the left takes a narrow room, `‹` bringing it back; none for a side that does not shrink. */
  strip?: ReactNode;
  /** The desk covers Desk's chat whole (`⤢`, PRD desk-own-desk B40). */
  expanded?: boolean;
  /** The side covers the room whole: the conversation's desk standing there, widened with `⤢`. */
  cover?: boolean;
  /** The widths the core keeps; null until the operator drags one. */
  widths: { view_width: number | null; session_width: number | null };
  onDim: () => void;
  onWidth: (panel: "view_width" | "session_width", width: number) => void;
  /** Told when the room becomes too narrow for a right side beside the chat, or wide enough again (drawing 13), whatever stands there now. */
  onNarrow?: (narrow: boolean) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [room, available, reach] = useRoomWidth();
  const [guide, setGuide] = useState<number | null>(null);
  // A drag of the side's edge wider than the chat's line width leaves it, which the operator chose for as long as the side
  // stays open (option B: the chat then narrows by what the drag took).
  const [grown, setGrown] = useState(false);
  const open = side !== null;
  useLayoutEffect(() => {
    if (!open) setGrown(false);
  }, [open]);
  const measure = folded && !grown && available > 0 ? tokenPx("--size-editor-measure") : null;
  const placed = roomWidths(available, reach, widths, side !== null, panel !== null, strip !== null ? DESK_WIDTHS.strip : null, measure);
  const narrow = available > 0 && roomWidths(available, reach, widths, true, false, null, measure).sessionFloats;
  useLayoutEffect(() => {
    if (available > 0) onNarrow?.(narrow);
  }, [narrow, available > 0]);
  // The desk moves without changing size when the session beside it opens,
  // closes or changes width, which no resize of a page's slot reports: each
  // render of the room places the desk's pages again, at most once a frame,
  // and the host is sent nothing when a page's rectangle did not move.
  useLayoutEffect(() => noteShellLayer());
  const state = panel !== null ? "panel" : side !== null ? (glance ? "glance" : "side") : "closed";
  return (
    <div ref={room} className="relative flex min-h-0 min-w-0 flex-1" data-desk-room={state}>
      <main className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-chat-column="true">{chat}</main>
      {side !== null ? (
        <aside
          aria-label={glance ? t("desk.glance.title") : t("desk.room.side")}
          className={cn("z-20 flex min-h-0 flex-col border-l border-border bg-background outline-none", cover ? "absolute inset-0" : placed.sessionFloats ? "absolute inset-y-0 right-0 shadow-overlay" : "relative shrink-0")}
          style={cover ? undefined : { width: placed.session }}
          data-desk-session-panel={cover ? "cover" : placed.sessionFloats ? "over" : "docked"}
          // One place for Escape (`ESCAPE_PLACE`): with the keyboard anywhere in it, Escape stops only the ■ standing
          // in it, and a press on its words keeps the keyboard here rather than letting it fall to the page.
          tabIndex={-1}
          {...{ [ESCAPE_PLACE]: "true" }}
          data-desk-find-scope="side"
          data-desk-side-strip={placed.stripped ? "true" : undefined}
        >
          {placed.stripped ? strip : null}
          {/* The side stays mounted under its strip, hidden: it owns what the left draws of it (a thread's list), which
              must keep following the core while only its strip shows. */}
          <div className={cn("flex min-h-0 min-w-0 flex-1 flex-col", placed.stripped && "hidden")} data-desk-side-body={placed.stripped ? "hidden" : "shown"}>{side}</div>
        </aside>
      ) : null}
      {panel !== null ? (
        <>
          {/* The dim covers Desk's chat and the sidebar; the session panel stands above it, bright and usable (B17). */}
          <div aria-hidden="true" className="fixed inset-0 z-10 bg-scrim" data-desk-dim="true" onPointerDown={(event) => { event.preventDefault(); onDim(); }} />
          {/* Flush with the room's top and foot, so its strip lines up with Desk's head and the thread's. On the sidebar's
              layer and after it, so the sidebar's edge never covers the left's controls where the left reaches over it. */}
          <section
            aria-label={t("desk.room.tabs")}
            className="absolute inset-y-0 z-30 flex min-h-0 min-w-0 overflow-hidden border-l border-border bg-background shadow-overlay"
            style={placed.stripped ? { right: placed.session, width: placed.view } : placed.panelCovers || expanded ? { left: 0, right: placed.session } : { right: placed.session, width: placed.view }}
            data-desk-tab-panel="left"
            data-desk-expanded={expanded ? "true" : undefined}
          >
            {panel}
          </section>
          {placed.panelCovers || expanded ? null : <DeskEdge kind="view" label={t("desk.room.viewWidth")} right={placed.session} width={placed.view} min={DESK_WIDTHS.viewMin} max={Math.max(DESK_WIDTHS.viewMin, placed.viewMax)} onGuide={setGuide} onLand={(width) => onWidth("view_width", width)} />}
        </>
      ) : null}
      {side !== null && !placed.stripped && !cover ? <DeskEdge kind="session" label={t("desk.room.sessionWidth")} right={0} width={placed.session} min={DESK_WIDTHS.sessionMin} max={Math.max(DESK_WIDTHS.sessionMin, available - (panel !== null ? DESK_WIDTHS.viewMin : DESK_WIDTHS.chatMin))} onGuide={setGuide} onLand={(width) => { if (measure !== null && width > placed.session) setGrown(true); onWidth("session_width", width); }} /> : null}
      {guide !== null ? (
        <div className="pointer-events-none absolute inset-y-0 z-40 flex w-sm justify-center" style={{ right: guide - EDGE_HALF }} data-desk-guide="true">
          <DividerGrip />
        </div>
      ) : null}
    </div>
  );
}
