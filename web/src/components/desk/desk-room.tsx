import { EllipsisIcon, PanelRightIcon, SettingsIcon } from "lucide-react";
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
import type { DeskBot } from "../../snapshot";
import type { NowPart } from "../../deskNow";
import { NowButton } from "./glance-now";
import { FileDropZone } from "./file-drop";
import { ESCAPE_PLACE } from "../../escapeStops";
import { useDeskFocusSide } from "../../viewFocus";
import { FocusVeil } from "../focus-veil";
import { EntryDropdown, type MenuEntry } from "../entry-menu";

/** One arrow key on a focused edge moves it this many pixels, as the lane's divider does. */
const EDGE_STEP = 32;

/**
 * The room's head (PRD hide-bot-threads B4; Hide Bot 2 B7, B11; drawing ⑪ ①; operator decision 2026-12-10, thread #85):
 * the bot's face and name, and at the
 * right the bot's threads in 내 차례, 읽을 것 and 작업 중 as one pill (`NowButton`), whose press brings the 개요 tab forward
 * at its top, then `⋯`, the conversation's menu, whose `새 주제로 시작` starts a new topic (mission-163), then `⚙`, the bot's settings, which stands in this head whatever the panel shows, folded or with a thread
 * open, pressed while the settings stand over the panel, and pressed again closes them (operator 2026-12-13). The agent a
 * new post goes to is the box's agent bar's. The head spans the room over the conversation and the panel (mission-168,
 * frame 1), and the panel's unfold stands at its end while the panel is folded. Leaving is the bot's tile in the sidebar
 * and the recent-tab chord (operator decision 2026-11-27).
 */
export function DeskChatHead({ bot = null, now = [], settings = null, onTopic = null, onNow, onUnfold = null, talking = false }: {
  /** The bot whose room this is; null on a core before many bots, whose one room is Hide Bot's. */
  bot?: DeskBot | null;
  /** The groups that hold a thread of the bot, as the core counted them (`nowParts`). */
  now?: readonly NowPart[];
  /** `⚙`: whether the bot's settings stand at the right, and the press that stands or closes them; null on a core before many bots, which keeps no bot settings. */
  settings?: { open: boolean; onToggle: () => void } | null;
  /** `새 주제로 시작` in the conversation's menu; null while the room holds no conversation to start over from. */
  onTopic?: (() => void) | null;
  onNow?: () => void;
  /** The panel is folded away: this unfolds it. */
  onUnfold?: (() => void) | null;
  /** The room's box is in talk mode: `· 대화 중` after the bot's name (docs/ui-behavior/voice-input.md, Talk mode). */
  talking?: boolean;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      <span className="flex min-w-0 flex-1 items-center gap-sm" data-desk-head-bot={bot?.id}>
        {bot ? <BotFace bot={bot} size="row" /> : <HideBotFace className="size-(--size-agent-badge-compact)" />}
        <span className="min-w-0 max-w-(--size-desk-head-name) shrink-0 truncate text-title font-semibold text-foreground">{bot?.name ?? t("desk.name")}</span>
        {talking ? <span className="shrink-0 text-caption text-muted-foreground" data-desk-head-talking="true">{`· ${t("voice.talk.inTalk")}`}</span> : null}
      </span>
      <NowButton parts={now} onOpen={onNow} />
      {onTopic ? <RoomMenu onTopic={onTopic} /> : null}
      {settings ? (
        <Hint label={t("deskBots.menu.settings")}>
          <Button variant={settings.open ? "tint" : "ghost"} size="icon" className={cn(!settings.open && "text-subtle-foreground")} aria-label={t("deskBots.menu.settings")} aria-pressed={settings.open} data-desk-head-settings={settings.open ? "open" : "closed"} onClick={settings.onToggle}><SettingsIcon /></Button>
        </Hint>
      ) : null}
      {onUnfold ? (
        <Hint label={t("desk.roomPanel.unfold")}>
          <Button variant="ghost" size="icon" className="text-subtle-foreground" aria-label={t("desk.roomPanel.unfold")} data-room-panel-unfold="true" onClick={onUnfold}><PanelRightIcon /></Button>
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
      trigger={<Button variant="ghost" size="icon" className={cn("text-subtle-foreground", size === "phone" && "size-(--size-touch-target)")} aria-label={label} data-desk-room-more="true"><EllipsisIcon /></Button>}
    />
  );
}

/** Desk's chat column: the conversation and the composer at the foot, all one place to drop files into the composer. `scrollRef` is the conversation's scroller. */
export function DeskChatColumn({ find = null, children, composer, tray = null, dragging = false, scrollRef }: { /** The room's find bar, at its top while ⌘F has it open (`DeskFindBar`). */ find?: ReactNode; children: ReactNode; composer: ReactNode; /** The box's files: a file dropped anywhere on the column attaches there (Doop L). */ tray?: ComposerTray | null; /** A drag of files in progress, for review. */ dragging?: boolean; scrollRef?: Ref<HTMLDivElement> }) {
  return (
    <FileDropZone tray={tray} dragging={dragging} className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-chat-drop="true" data-desk-find-scope="room">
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

/** The room's head row: the bot's face and name at its left, its counts and buttons at its right (`DeskChatHead`). */
export function DeskRoomHead({ children }: { children: ReactNode }) {
  return <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md text-caption" data-desk-chat-head="true">{children}</div>;
}

/**
 * Desk's room (PRD desk-2-ui D-01, D-05, D-06, D-12, B1, B2, B17, B22-B24;
 * PRD desk-own-desk D-05, B16; operator decision 2026-12-09, thread #66;
 * mission-168, frames 1, 20): its head across the room, then Desk's chat in
 * the middle and its right panel (`side`: the panel's tabs, or the bot
 * settings over them) docked at the right at its width, half the room until
 * the operator drags its edge (`session_width`), the chat narrowing by it and
 * keeping its own floor, under which the panel floats over it (too narrow
 * for both); `⤢` widens the panel over the whole room (`wide`). The left
 * (`panel`: a thread's desk or one session, with a tree column or not) floats
 * at the panel's left edge, or at the window's right edge with nothing at the
 * right, as a card set in by `--spacing-sm` with round corners and a light
 * shadow (frame 23 section 2), on its left only where it reaches the room's
 * left, since elsewhere its left border is the edge that drags its width; while
 * it shows, the chat and the sidebar dim by half the scrim and a press there
 * folds it. The two edges drag the left's and the panel's widths
 * (`view_width`, `session_width`). In a room too narrow for the left's floor
 * beside the panel, a side with a `strip` (a thread's) shrinks to it and the
 * left takes the rest (operator decision 2026-12-09, thread #66, frame 2 좁은
 * 창).
 */
export function DeskRoom({ head = null, chat, side = null, panel = null, strip = null, expanded = false, wide = false, widths, onDim, onWidth, onNarrow }: {
  /** The room's head, across the conversation and the panel (`DeskRoomHead`). */
  head?: ReactNode;
  chat: ReactNode;
  /** The right panel, at `session_width`; null while it is folded. */
  side?: ReactNode;
  panel?: ReactNode;
  /** What the side shrinks to while the left takes a narrow room, `‹` bringing it back; none for a side that does not shrink. */
  strip?: ReactNode;
  /** The desk covers Desk's chat whole (`⤢`, PRD desk-own-desk B40). */
  expanded?: boolean;
  /** The panel covers the room whole (its `⤢`, frame 1). */
  wide?: boolean;
  /** The widths the core keeps; null until the operator drags one. */
  widths: { view_width: number | null; session_width: number | null };
  onDim: () => void;
  onWidth: (panel: "view_width" | "session_width", width: number) => void;
  /** Told when the room becomes too narrow for the panel beside the chat, or wide enough again (drawing 13), whatever stands there now. */
  onNarrow?: (narrow: boolean) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [room, available, reach] = useRoomWidth();
  const [guide, setGuide] = useState<number | null>(null);
  const focusSide = useDeskFocusSide();
  const placed = roomWidths(available, reach, widths, side !== null, panel !== null, strip !== null ? DESK_WIDTHS.strip : null);
  const narrow = available > 0 && roomWidths(available, reach, widths, true).sessionFloats;
  const cover = wide && side !== null && !placed.stripped;
  // Soft veil applies only when both the main conversation and right panel sit
  // side by side; folded, widened, narrow floating, or left-card-scrimmed rooms
  // leave one side active with no veil (`docs/ui-behavior/hide-bot/room.md`).
  const bothShown = side !== null && panel === null && !cover && !(available > 0 && placed.sessionFloats) && !placed.stripped;
  const chatVeiled = bothShown && focusSide === "side";
  const sideVeiled = bothShown && focusSide === "centre";
  // The left covers the room from its left: no edge drags its width there.
  const leftCovers = placed.panelCovers || expanded;
  useLayoutEffect(() => {
    if (available > 0) onNarrow?.(narrow);
  }, [narrow, available > 0]);
  // The desk moves without changing size when the session beside it opens,
  // closes or changes width, which no resize of a page's slot reports: each
  // render of the room places the desk's pages again, at most once a frame,
  // and the host is sent nothing when a page's rectangle did not move.
  useLayoutEffect(() => noteShellLayer());
  const state = panel !== null ? "panel" : side !== null ? "side" : "closed";
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
    {head}
    <div ref={room} className="relative flex min-h-0 min-w-0 flex-1" data-desk-room={state}>
      <main className="relative isolate flex min-h-0 min-w-0 flex-1 flex-col" data-desk-chat-column="true">
        {chat}
        {bothShown ? <FocusVeil soft veiled={chatVeiled} className="z-20" data-desk-veil={chatVeiled ? "true" : "false"} /> : null}
      </main>
      {side !== null ? (
        <aside
          aria-label={t("desk.room.side")}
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
          {bothShown ? <FocusVeil soft veiled={sideVeiled} className="z-20" data-desk-veil={sideVeiled ? "true" : "false"} /> : null}
        </aside>
      ) : null}
      {panel !== null ? (
        <>
          {/* The dim covers Desk's chat and the sidebar at half the scrim, the left being a card over it rather than a
              modal; the session panel stands above it, bright and usable (B17). */}
          <div aria-hidden="true" className="fixed inset-0 z-10 bg-scrim/50" data-desk-dim="true" onPointerDown={(event) => { event.preventDefault(); onDim(); }} />
          {/* The left's place spans the room's height at its width, so its reach over the sidebar is measured as before;
              the card is set in from it, a press in the margin falling through to the dim, its left border on the place's
              edge, where the width's edge stands, unless the left covers the room. On the sidebar's layer and after it, so
              the sidebar's edge never covers the left's controls where it reaches over it. */}
          <section
            aria-label={t("desk.room.tabs")}
            className={cn("pointer-events-none absolute inset-y-0 z-30 flex min-h-0 min-w-0 py-sm pr-sm", leftCovers && "pl-sm")}
            style={placed.stripped ? { right: placed.session, width: placed.view } : leftCovers ? { left: 0, right: placed.session } : { right: placed.session, width: placed.view }}
            data-desk-tab-panel="left"
            data-desk-expanded={expanded ? "true" : undefined}
          >
            <div className="pointer-events-auto flex min-h-0 min-w-0 flex-1 overflow-hidden rounded-lg border border-border bg-background shadow-raised" data-desk-left-card="true">
              {panel}
            </div>
          </section>
          {leftCovers ? null : <DeskEdge kind="view" label={t("desk.room.viewWidth")} right={placed.session} width={placed.view} min={DESK_WIDTHS.viewMin} max={Math.max(DESK_WIDTHS.viewMin, placed.viewMax)} onGuide={setGuide} onLand={(width) => onWidth("view_width", width)} />}
        </>
      ) : null}
      {side !== null && !placed.stripped && !cover ? <DeskEdge kind="session" label={t("desk.roomPanel.width")} right={0} width={placed.session} min={DESK_WIDTHS.sessionMin} max={Math.max(DESK_WIDTHS.sessionMin, available - (panel !== null ? DESK_WIDTHS.viewMin : DESK_WIDTHS.chatMin))} onGuide={setGuide} onLand={(width) => onWidth("session_width", width)} /> : null}
      {guide !== null ? (
        <div className="pointer-events-none absolute inset-y-0 z-40 flex w-sm justify-center" style={{ right: guide - EDGE_HALF }} data-desk-guide="true">
          <DividerGrip />
        </div>
      ) : null}
    </div>
    </div>
  );
}
