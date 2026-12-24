// What's new scene for Hide & Peek (Labs; docs/ui-behavior/ask-hotkey.md): from whatever apps are open, the shortcut
// calls Hide. A desktop stands with its menu bar and three everyday apps open on it, a calendar, a browser on a weather
// page and a messenger's group chat in front, with the desk Hide at the bottom right. The chord is pressed: the small
// window unfolds over the desk Hide with the keyboard in its box, and as the pointer goes from app to app the window under
// it wears the pick's lime ring and the label beside the pointer shows Hide's face with that app's icon and name. A drag
// over the messenger's chat marks a region, drawn live with its size and the rest dimmed, and once let go it is the box's
// chip (`<앱> · 고른 영역`). The question is typed and sent: the pick ends, the overlay goes, and the bot answers in the
// small window. Then a follow-up asks Hide to reply in the chat: Hide writes the words into the messenger's own box in
// the background (`hide app fill`, docs/ui-behavior/ask-window/app-act.md), and since a send is a step hard to undo
// it asks once in the small window with the product's own card (docs/ui-behavior/ask-confirm.md); the operator presses
// 보내기, Hide presses the messenger's send with the press arrow shown for that moment, the message lands in the chat
// as the operator's, and Hide says it is done. The small window is the page's own parts at their real size (`AskCard`, `AskHead`, `AskBox`,
// `AttachButton`, `DeskChat` at the window's size); the overlay's ring, drag, picked region and label are drawn as
// `desktop/static/pick.css` draws them, from the same tokens. The apps are generic lookalikes in Hide's own tokens with plain names, never a real product's name, mark
// or look; the apps, the chat, the question and the answer are examples, never the operator's.

import { ArrowUpIcon, CloudIcon, CloudRainIcon, CloudSunIcon, SunIcon } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { AskBox, AskCard, AskHead, AttachButton } from "../../ask/AskApp";
import { useAskHotkey } from "../../askHotkey";
import type { DeskItem } from "../../desk";
import { keySystem } from "../../host";
import { ASK_WINDOW, CARD_SHADOW, type AskBundle, type AskPicked } from "../../hostAsk";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { displayChord, type KeySystem } from "../../shortcuts";
import { HideBotFace } from "../bot-mark";
import { DeskChat, type DeskChatActions } from "../desk/desk-chat";
import { Kbd } from "../ui/kbd";
import { ScenePointer, type PointerPlace } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const HIDE_PEEK_LOOP_MS = 14_500;
/** The chord is pressed over the browser: the overlay comes up and the small window unfolds over the desk Hide. */
const PRESSED = 800;
/** The pointer goes to the calendar, and the ring with it. */
const OVER_CALENDAR = 1_600;
/** The pointer goes to the messenger's chat. */
const OVER_MESSENGER = 2_400;
/** The pointer goes to where the drag begins, at the chat's first line. */
const TO_DRAG = 3_000;
/** The drag begins, and runs to its far corner over the chat's last line. */
const DRAGGING = 3_600;
/** Let go: the region is the pick, its chip in the box. */
const PICKED = 4_400;
/** The question is typed, a few letters at a time. */
const TYPING = 4_800;
const TYPED = 6_200;
/** Sent: the pick ends, the overlay goes, the bot thinks. */
const SENT = 6_600;
/** The bot answers. */
const ANSWERED = 8_000;
/** The follow-up is typed in the small window's box. */
const FOLLOW = 8_600;
const FOLLOWED = 9_400;
/** Sent: Hide works on it. */
const ASKED_AGAIN = 9_600;
/** Hide has written the reply into the messenger's own box. */
const FILLED = 10_200;
/** A send is hard to undo: the card asks once in the small window. */
const CONFIRM = 10_800;
/** The operator presses 보내기 on the card. */
const ALLOWED = 11_800;
/** Hide presses the messenger's send in the background, its arrow shown while the press runs. */
const PRESSING = 12_100;
/** The message is in the chat, the box empty again. */
const LANDED = 12_500;
/** Hide says it is done. */
const DONE = 13_000;
/** The moment a still picture shows: the reply sent, in the chat and told in the small window. */
export const HIDE_PEEK_STILL_MS = 13_900;

/** The stage's real size in CSS px (760 by 620, `STAGE_SHAPE`), which the windows below are placed in. */
const STAGE = { width: 760, height: 620 };
/** The desk Hide, 56 DIPs, 24 in from the work area's bottom right. */
const DESK_HIDE = { size: 56, inset: 24 };

type AppName = "calendar" | "browser" | "messenger";
type Rect = { left: number; top: number; width: number; height: number };
/** Each app's window on the desktop, back to front, in the stage's px: the messenger in front, clear of the small window. */
const WINDOWS: Record<AppName, Rect> = {
  calendar: { left: 278, top: 44, width: 236, height: 226 },
  browser: { left: 492, top: 92, width: 244, height: 240 },
  messenger: { left: 24, top: 112, width: 260, height: 460 },
};

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

const noop = () => undefined;
const SILENT: DeskChatActions = {
  onOpen: noop, onAnswer: noop, onCancel: noop, onRequeue: noop, onRetry: noop, onMission: noop,
  onAsk: () => Promise.resolve(false), onCopy: () => Promise.resolve(false), onMention: noop,
};
const NOTHING_YET = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/** The scene's own words, each `whatsNewScene.hidePeek.<word>` in every language. */
type Word = "messenger" | "calendar" | "browser" | "group" | "friend1" | "friend2" | "said1" | "said2" | "said3" | "said4" | "question" | "title" | "answer" | "follow" | "reply" | "sent" | "page" | "weather" | "month" | "event";

/** The apps, the chat, the question and the answer in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const key = (name: Word) => t(`whatsNewScene.hidePeek.${name}`);
  const names: Record<AppName, string> = { messenger: key("messenger"), calendar: key("calendar"), browser: key("browser") };
  const chat = [
    { from: key("friend1"), text: key("said1") },
    { from: null, text: key("said2") },
    { from: key("friend1"), text: key("said3") },
    { from: key("friend2"), text: key("said4") },
  ];
  const group = key("group");
  const bundle: AskBundle = {
    v: 2, kind: "region", unit: "point", capturedAt: 0, readAt: 0, app: { name: names.messenger, pid: 1 },
    window: { id: "w1", title: group, bounds: [WINDOWS.messenger.left, WINDOWS.messenger.top, WINDOWS.messenger.width, WINDOWS.messenger.height], frame: "visible", url: null }, focus: null,
    pieces: chat.map(({ from, text }) => ({ role: "text", text: from ? `${from}: ${text}` : text, depth: 0, bounds: null, visible: true })),
    elements: [], region: { screen: [CHAT.left, CHAT.top, CHAT.width, CHAT.height], window: [CHAT.left - WINDOWS.messenger.left, CHAT.top - WINDOWS.messenger.top, CHAT.width, CHAT.height] }, image: null,
    completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "failed" },
  };
  return {
    names, group, chat, bundle, question: key("question"), title: key("title"), answer: key("answer"),
    page: key("page"), weather: key("weather"), month: key("month"), event: key("event"),
    picked: t("ask.target.region", { app: names.messenger }),
    follow: key("follow"), reply: key("reply"), sent: key("sent"),
    // Hide's own card before a send, in the words the desktop host writes it (`native.ask.final.*`): what goes where, then the words.
    confirm: `${t("native.ask.final.send", { place: t("native.ask.final.place", { app: names.messenger, title: group }) })}\n\n${key("reply")}`,
    choices: [t("native.ask.final.yes.send"), t("ask.mini.myself")],
    menus: [t("native.menu.file"), t("native.menu.edit"), t("native.menu.view"), t("native.menu.window"), t("native.menu.help")],
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= DONE) return "done";
  if (at >= LANDED) return "landed";
  if (at >= PRESSING) return "pressing";
  if (at >= ALLOWED) return "allowed";
  if (at >= CONFIRM) return "confirm";
  if (at >= FILLED) return "filled";
  if (at >= ASKED_AGAIN) return "asked-again";
  if (at >= FOLLOW) return "follow";
  if (at >= ANSWERED) return "answered";
  if (at >= SENT) return "sent";
  if (at >= TYPING) return "typing";
  if (at >= PICKED) return "picked";
  if (at >= DRAGGING) return "dragging";
  if (at >= OVER_MESSENGER) return "over-messenger";
  if (at >= OVER_CALENDAR) return "over-calendar";
  if (at >= PRESSED) return "pressed";
  return "desktop";
}

/** The app the pointer is over while the overlay is up. */
function overAt(at: number): AppName {
  if (at >= OVER_MESSENGER) return "messenger";
  if (at >= OVER_CALENDAR) return "calendar";
  return "browser";
}

/** Where the pointer stands at `at`, in the stage's px: on the browser's page, on the calendar where it shows, on the chat, then at the region's first corner, dragged to its far one, and back inside the messenger clear of the small window. */
const POINTS: Record<AppName, { left: number; top: number }> = {
  browser: { left: 560, top: 210 },
  calendar: { left: 380, top: 160 },
  messenger: { left: 150, top: 220 },
};
function pointerAt(at: number, region: Rect): PointerPlace {
  const point = at >= PICKED + 200 ? POINTS.messenger
    : at >= DRAGGING + 100 ? { left: region.left + region.width, top: region.top + region.height }
    : at >= TO_DRAG ? { left: region.left, top: region.top }
    : POINTS[at < PRESSED ? "browser" : overAt(at)];
  return { left: (point.left / STAGE.width) * 100, top: (point.top / STAGE.height) * 100 };
}

/** The region the drag marks, in the stage's px, until the chat's lines are measured (a still picture in a test has no layout). */
const CHAT: Rect = { left: 34, top: 322, width: 240, height: 200 };

/** Where the region stands, in the stage's px: around the chat's lines, a little outside them, measured again as their size settles (the fonts coming in). */
function useRegion(scene: RefObject<HTMLElement | null>): Rect {
  const [rect, setRect] = useState<Rect>(CHAT);
  useLayoutEffect(() => {
    const root = scene.current;
    const lines = root?.querySelector("[data-scene-lines]");
    if (!root || !lines) return;
    const measure = () => {
      const stage = root.getBoundingClientRect();
      const talk = lines.getBoundingClientRect();
      if (stage.width === 0 || stage.height === 0 || talk.width === 0) return;
      const scale = STAGE.width / stage.width;
      const pad = 8;
      const next = { left: (talk.left - stage.left) * scale - pad, top: (talk.top - stage.top) * scale - pad, width: talk.width * scale + pad * 2, height: talk.height * scale + pad * 2 };
      setRect((was) => (Math.abs(was.left - next.left) + Math.abs(was.top - next.top) + Math.abs(was.width - next.width) + Math.abs(was.height - next.height) < 1 ? was : next));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(lines);
    observer.observe(root);
    return () => observer.disconnect();
  }, [scene]);
  return rect;
}

const percent = (rect: Rect) => ({ left: `${(rect.left / STAGE.width) * 100}%`, top: `${(rect.top / STAGE.height) * 100}%`, width: `${(rect.width / STAGE.width) * 100}%`, height: `${(rect.height / STAGE.height) * 100}%` });

/**
 * Where the part `target` stands, in percent of the scene, at the share `inside` of its box: measured at each moment, and
 * again whenever the scene or the small window's conversation changes size, scrolls or ends a motion, since the
 * conversation lays its rows out and scrolls to its newest after they come in, the small window unfolds, and a still
 * moment draws no next frame. `fallback` until a part has been measured (a still picture
 * in a test has no layout).
 */
function usePlace(scene: RefObject<HTMLElement | null>, target: string, inside: { x: number; y: number }, fallback: PointerPlace, at: number): PointerPlace {
  const [place, setPlace] = useState(fallback);
  useLayoutEffect(() => {
    const root = scene.current;
    if (!root) return;
    const measure = () => {
      const stage = root.getBoundingClientRect();
      const part = root.querySelector(target)?.getBoundingClientRect();
      if (!part || stage.width === 0 || stage.height === 0) return;
      const left = ((part.left + part.width * inside.x - stage.left) / stage.width) * 100;
      const top = ((part.top + part.height * inside.y - stage.top) / stage.height) * 100;
      setPlace((was) => (Math.abs(was.left - left) < 0.2 && Math.abs(was.top - top) < 0.2 ? was : { left, top }));
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(root);
    if (observer) root.querySelectorAll("[data-scene-rows]").forEach((rows) => observer.observe(rows));
    // The conversation keeps its newest row in sight by scrolling, and the small window unfolds and its rows rise in:
    // each moves a part without resizing anything.
    const moves = ["scroll", "animationend", "transitionend"];
    for (const move of moves) root.addEventListener(move, measure, true);
    return () => {
      observer?.disconnect();
      for (const move of moves) root.removeEventListener(move, measure, true);
    };
  }, [scene, target, inside.x, inside.y, at]);
  return place;
}

/** The first letters of `words` typed by `at`, between `from` and `to`. */
function typed(words: string, at: number, from: number, to: number): string {
  return words.slice(0, Math.ceil(words.length * Math.min(1, (at - from) / (to - from))));
}

/**
 * Where Hide presses in the background, for the moment the press runs: the small arrow the desktop host draws at the
 * point (`desktop/src/main/ask/act/arrow.ts`, `ARROW_PAGE`), its path and size, growing in, in the theme's ink with a
 * ring of its ground.
 */
function PressArrow({ place }: { place: PointerPlace }) {
  // The arrow's tip, 2 px into its 28 px box, stands on the point.
  return (
    <svg className="wns-pop pointer-events-none absolute z-10 -mt-xxs -ml-xxs size-(--size-control) origin-top-left" style={{ left: `${place.left}%`, top: `${place.top}%` }} viewBox="0 0 28 28" aria-hidden data-scene-arrow="true">
      <path d="M2 2 L2 22 L8 16 L12 26 L16 24 L12 14 L21 14 Z" className="fill-foreground stroke-background" strokeWidth={2} strokeLinejoin="round" />
    </svg>
  );
}

/** The chord that calls Hide & Peek: the operator's own once the app says it, else this system's default. */
function useChord(): string {
  const status = useAskHotkey();
  return useMemo(() => status?.chord ?? defaultChord(keySystem()), [status]);
}
const defaultChord = (system: KeySystem) => displayChord(system === "mac" ? { code: "Space", meta: true, shift: true } : { code: "Space", ctrl: true, shift: true }, system);

export function HidePeekScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const chord = useChord();
  const icons = useAppIcons();
  const scene = useRef<HTMLDivElement>(null);
  const region = useRegion(scene);
  const picking = at >= PRESSED && at < SENT;
  const dragging = at >= DRAGGING && at < PICKED;
  const picked = at >= PICKED && at < SENT;
  const over = overAt(at);
  const ringed = picking && !dragging && !picked ? over : null;
  const pointer = pointerAt(at, region);
  // The drag's rectangle grows from its first corner with the pointer, both gliding the same way (`wns-glide`).
  const drawn = at >= DRAGGING + 100 ? region : { ...region, width: 0, height: 0 };
  const draft = at >= TYPING && at < SENT ? typed(told.question, at, TYPING, TYPED) : at >= FOLLOW && at < ASKED_AGAIN ? typed(told.follow, at, FOLLOW, FOLLOWED) : "";
  // Back for the card: the operator's own pointer goes to 보내기 and presses it.
  const allow = usePlace(scene, '[data-scene-ask="talk"] [data-desk-ask-choice="0"]', { x: 0.6, y: 0.4 }, { left: 78, top: 64 }, at);
  const send = usePlace(scene, "[data-scene-send]", { x: 0.5, y: 0.5 }, { left: 34, top: 89 }, at);
  const pointing = at >= CONFIRM + 300 && at < PRESSING;
  const update: AskPicked | null = picked ? { session: "scene", pick: 1, picking: true, folded: false, state: "ready", target: { kind: "region", app: told.names.messenger, title: "" }, icon: icons.messenger, preview: null, maxHeight: ASK_WINDOW.maxHeight, tail: null, height: null, bundle: told.bundle, failure: null } : null;
  return (
    <div ref={scene} className={cn("hide-peek-desktop relative overflow-hidden text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-peek" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{PICK_CSS}</style>
      <MenuBar told={told} />
      <AppWindow app="calendar" title={told.names.calendar} icon={icons.calendar}><CalendarPage told={told} /></AppWindow>
      <AppWindow app="browser" title={told.page} icon={icons.browser}><WeatherPage told={told} /></AppWindow>
      <AppWindow app="messenger" title={told.names.messenger} icon={icons.messenger} front><ChatPage told={told} at={at} /></AppWindow>
      {/* The overlay over every app: the ring of the window under the pointer; while a drag runs, what lies outside it dims and its size stands beside it; let go, the region keeps a dashed edge and its tag. */}
      {ringed ? <span key={ringed} className="wns-fade hide-peek-ring pointer-events-none absolute rounded-lg" style={percent(WINDOWS[ringed])} data-scene-ring={ringed} /> : null}
      {dragging ? (
        <span className="wns-glide wns-fade hide-peek-drag pointer-events-none absolute" style={percent(drawn)} data-scene-drag="true">
          <span className="absolute right-0 bottom-full mb-xs flex h-(--size-control-sm) items-center whitespace-nowrap rounded-xs border border-border bg-popover px-sm text-micro font-medium tabular-nums shadow-raised">{`${Math.round(region.width)} × ${Math.round(region.height)}`}</span>
        </span>
      ) : null}
      {picked ? (
        <span className="hide-peek-region pointer-events-none absolute" style={percent(region)} data-scene-region="picked">
          <span className="wns-pop absolute bottom-full left-0 mb-xs flex h-(--size-control-sm) items-center whitespace-nowrap rounded-xs bg-primary px-sm text-micro font-medium text-primary-foreground shadow-raised">{told.picked}</span>
        </span>
      ) : null}
      <DeskHide picking={picking} />
      {at >= PRESSED ? (
        <div className="absolute" style={{ right: DESK_HIDE.inset - CARD_SHADOW.side, bottom: DESK_HIDE.inset + DESK_HIDE.size - CARD_SHADOW.bottom + 8, width: ASK_WINDOW.width + CARD_SHADOW.side * 2 }} data-scene-ask={at >= SENT ? "talk" : "picking"}>
          <AskCard platform="darwin" picking={picking} tail={{ side: "down", x: ASK_WINDOW.width - DESK_HIDE.size / 2 }}>
            <AskHead platform="darwin" title={at >= SENT ? told.title : t("ask.keys.new")} canOpen={draft !== ""} onMove={noop} onHistory={noop} onNew={noop} onOpen={noop} onFold={noop} />
            {at >= SENT ? <Talk told={told} at={at} /> : null}
            <AskBox update={update} draft={draft} voice="whats-new-hide-peek" talking={at >= SENT} lead={<AttachButton picking={picking} onPress={noop} />} onChange={noop} onSend={noop} onRemove={noop} />
          </AskCard>
        </div>
      ) : null}
      {picking ? <PickLabel place={pointer} named={dragging ? null : told.names[over]} icon={icons[over]} /> : null}
      {at >= PRESSED && at < OVER_CALENDAR ? (
        <div className="wns-pop absolute inset-x-0 top-xxxl flex justify-center">
          <Kbd className="bg-popover px-md py-xs text-subhead shadow-overlay" data-scene-chord="true">{chord}</Kbd>
        </div>
      ) : null}
      {pointing ? <ScenePointer left={allow.left} top={allow.top} shown pressed={at >= ALLOWED && at < ALLOWED + 400} /> : <ScenePointer left={pointer.left} top={pointer.top} shown={at < SENT} pressed={at >= DRAGGING && at < DRAGGING + 400} />}
      {at >= PRESSING && at < LANDED ? <PressArrow place={send} /> : null}
    </div>
  );
}

/**
 * The desktop's ground, a soft wash of the theme's own colours over the work area's ground, and its menu bar; and the
 * overlay's marks as `desktop/static/pick.css` draws them: the window under the pointer ringed in lime with a soft glow,
 * a running drag's edge with what lies outside it dimmed to about a fifth (`--pick-drag-dim`), and a picked region's
 * dashed edge.
 */
const PICK_CSS = `
[data-whats-new-scene="hide-peek"].hide-peek-desktop { background: radial-gradient(circle at 15% 0%, color-mix(in srgb, var(--primary) 16%, transparent), transparent 55%), radial-gradient(circle at 90% 100%, color-mix(in srgb, var(--agent-working) 22%, transparent), transparent 60%), var(--pane-canvas); }
[data-whats-new-scene="hide-peek"] .hide-peek-menubar { background: color-mix(in srgb, var(--popover) 72%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-ring { border: var(--size-selected-edge) solid var(--primary); box-shadow: 0 0 var(--spacing-md) color-mix(in srgb, var(--primary) 45%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-drag { border: var(--size-selected-edge) solid var(--primary); box-shadow: 0 0 0 100vmax color-mix(in srgb, var(--scrim) 62%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-region { border: var(--size-selected-edge) dashed var(--primary); }
`;

/** The menu bar of the app in front: its name, then its menus. */
function MenuBar({ told }: { told: Story }) {
  return (
    <div className="hide-peek-menubar absolute inset-x-0 top-0 flex h-(--size-control-sm) items-center gap-lg px-lg text-caption" data-scene-menubar="true">
      <span className="font-semibold">{told.names.messenger}</span>
      {told.menus.map((menu) => <span key={menu} className="text-subtle-foreground">{menu}</span>)}
    </div>
  );
}

/** An app's window: its title bar with the window buttons, its app's icon and its title, over what the app shows. */
function AppWindow({ app, title, icon, front = false, children }: { app: AppName; title: string; icon: string; front?: boolean; children: ReactNode }) {
  return (
    <div className="absolute flex flex-col overflow-hidden rounded-lg border border-border bg-card shadow-raised" style={percent(WINDOWS[app])} data-scene-app={app}>
      <div className="flex h-(--size-control) shrink-0 items-center gap-sm border-b border-border px-sm">
        <span className="flex gap-xs">{[0, 1, 2].map((dot) => <span key={dot} className="size-(--spacing-sm) rounded-full bg-border" />)}</span>
        <img src={icon} alt="" className="size-(--size-icon-sm)" />
        <span className={cn("truncate text-caption font-semibold", front ? "text-foreground" : "text-muted-foreground")}>{title}</span>
      </div>
      {children}
    </div>
  );
}

/** The calendar: the month, its days from a Tuesday, and the weekend's plan on its Saturday. */
function CalendarPage({ told }: { told: Story }) {
  const days = [...Array.from({ length: 2 }, () => null), ...Array.from({ length: 31 }, (_, index) => index + 1)];
  return (
    <div className="flex flex-1 flex-col gap-xs px-md py-sm">
      <span className="text-body font-semibold">{told.month}</span>
      <div className="grid grid-cols-7 gap-y-xxs text-center text-micro tabular-nums text-subtle-foreground">
        {days.map((day, index) => (
          <span key={index} className={cn("flex flex-col items-center", day === 26 && "font-semibold text-foreground")}>
            {day ?? ""}
            <span className={cn("size-(--spacing-xs) rounded-full", day === 26 ? "bg-agent-working" : "bg-transparent")} />
          </span>
        ))}
      </div>
      <span className="flex items-center gap-xs text-caption">
        <span className="h-(--size-icon-sm) w-(--spacing-xxs) rounded-full bg-agent-working" />
        <span className="tabular-nums text-subtle-foreground">26</span>
        <span className="truncate">{told.event}</span>
      </span>
    </div>
  );
}

/** The browser on a weather page: today's sky and the days after it. */
function WeatherPage({ told }: { told: Story }) {
  const days = [[SunIcon, 18], [CloudSunIcon, 16], [CloudIcon, 14], [CloudRainIcon, 12], [SunIcon, 17]] as const;
  return (
    <div className="flex flex-1 flex-col gap-md px-lg py-md">
      <div className="flex items-center gap-md">
        <SunIcon className="size-(--size-control-lg) text-warning" />
        <span className="text-display font-semibold tabular-nums">18°</span>
      </div>
      <span className="text-body text-subtle-foreground">{told.weather}</span>
      <div className="mt-auto flex justify-between border-t border-border pt-sm">
        {days.map(([Icon, degrees], index) => (
          <span key={index} className="flex flex-col items-center gap-xxs text-micro tabular-nums text-muted-foreground">
            <Icon className="size-(--size-icon-lg)" />
            {`${degrees}°`}
          </span>
        ))}
      </div>
    </div>
  );
}

/** The messenger's group chat: its name, the friends' lines with their names, the operator's own at the right, and the box to write in. */
function ChatPage({ told, at }: { told: Story; at: number }) {
  const chat = at >= LANDED ? [...told.chat, { from: null, text: told.reply }] : told.chat;
  const filled = at >= FILLED && at < LANDED;
  return (
    <>
      <div className="flex h-(--size-control-lg) shrink-0 items-center gap-sm border-b border-border px-md">
        <span className="flex size-(--size-control-sm) items-center justify-center rounded-full bg-face-tile text-caption font-semibold text-subtle-foreground">{Array.from(told.group)[0]}</span>
        <span className="truncate text-body font-semibold">{told.group}</span>
      </div>
      <div className="flex flex-1 flex-col justify-end px-md pb-md" data-scene-chat="true">
        <div className="flex flex-col gap-sm" data-scene-lines="true">
        {chat.map(({ from, text }) => (from ? (
          <span key={text} className="flex flex-col items-start gap-xxs">
            <span className="text-micro text-muted-foreground">{from}</span>
            <span className="max-w-[85%] break-keep rounded-lg bg-secondary px-md py-xs text-body">{text}</span>
          </span>
        ) : (
          <span key={text} className={cn("max-w-[85%] self-end break-keep rounded-lg bg-accent px-md py-xs text-body", text === told.reply && "wns-rise")} data-scene-said={text === told.reply ? "reply" : undefined}>{text}</span>
        )))}
        </div>
      </div>
      {/* The messenger's own box, which Hide writes into in the background, and its send. */}
      <div className="mx-sm mb-sm flex h-(--size-control) shrink-0 items-center gap-xs rounded-full border border-border pr-xxs pl-md" data-scene-box={filled ? "filled" : "empty"}>
        <span key={filled ? "filled" : "empty"} className="wns-fade min-w-0 flex-1 truncate text-body">{filled ? told.reply : ""}</span>
        <span className={cn("flex size-(--size-control-sm) shrink-0 items-center justify-center rounded-full", filled ? "bg-agent-working text-primary-foreground" : "bg-secondary text-muted-foreground")} data-scene-send="true">
          <ArrowUpIcon className="size-(--size-icon)" />
        </span>
      </div>
    </>
  );
}

/** Each app's icon as the system would hand it over: an example mark drawn in the theme's own colours. */
function useAppIcons(): Record<AppName, string> {
  return useMemo(() => {
    const style = getComputedStyle(document.documentElement);
    const color = (name: string) => style.getPropertyValue(name).trim() || "currentColor";
    const mark = (fill: string, glyph: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${fill}"/>${glyph}</svg>`)}`;
    const ink = color("--primary-foreground");
    return {
      messenger: mark(color("--agent-working"), `<path d="M9 11a3 3 0 0 1 3-3h8a3 3 0 0 1 3 3v6a3 3 0 0 1-3 3h-5l-4 3v-3a3 3 0 0 1-2-3z" fill="${ink}"/>`),
      calendar: mark(color("--destructive"), `<rect x="8" y="9" width="16" height="15" rx="2.5" fill="${ink}"/><rect x="11" y="7" width="2" height="5" rx="1" fill="${ink}"/><rect x="19" y="7" width="2" height="5" rx="1" fill="${ink}"/>`),
      browser: mark(color("--warning"), `<circle cx="16" cy="16" r="8" fill="none" stroke="${ink}" stroke-width="2"/><ellipse cx="16" cy="16" rx="3.5" ry="8" fill="none" stroke="${ink}" stroke-width="1.6"/><path d="M8 16h16" stroke="${ink}" stroke-width="1.6"/>`),
    };
  }, []);
}

/** The label beside the pointer while the overlay is up: Hide's face, and over a window its app's icon and name; the face alone while a drag runs. */
function PickLabel({ place, named, icon }: { place: PointerPlace; named: string | null; icon: string }) {
  return (
    <span className="wns-glide pointer-events-none absolute z-10 mt-lg ml-lg flex items-center gap-sm rounded-full bg-popover p-xs text-caption font-medium shadow-raised ring-1 ring-border" style={{ left: `${place.left}%`, top: `${place.top}%` }} data-scene-label={named ?? "face"}>
      <HideBotFace className="rounded-full" />
      {named ? (
        <>
          <img src={icon} alt="" className="size-(--size-icon)" />
          <span className="whitespace-nowrap pr-xs">{named}</span>
        </>
      ) : null}
    </span>
  );
}

/** The desk Hide at the bottom right, a lime ring on its corner while picking. */
function DeskHide({ picking }: { picking: boolean }) {
  return (
    <span className="absolute" style={{ right: DESK_HIDE.inset, bottom: DESK_HIDE.inset, width: DESK_HIDE.size, height: DESK_HIDE.size }} data-scene-desk-hide={picking ? "picking" : "rest"}>
      <HideBotFace className="size-full rounded-lg" />
      {picking ? <span className="wns-pop absolute -top-xxs -right-xxs size-(--size-icon-sm) rounded-full border-2 border-primary bg-popover" /> : null}
    </span>
  );
}

/** The conversation in the small window, the newest at its foot as the window keeps it: the question under the region it was asked over and its answer, then the follow-up, Hide's card before the send, the operator's 보내기 and Hide's word that it went. */
function Talk({ told, at }: { told: Story; at: number }) {
  const now = useMemo(() => Date.now(), []);
  const named = useMemo(() => new Map([[1, told.picked]]), [told.picked]);
  const working = (at < ANSWERED) || (at >= ASKED_AGAIN && at < CONFIRM) || (at >= ALLOWED && at < DONE);
  const items: DeskItem[] = [{ kind: "user", id: 1, text: told.question, at_ms: now, mentions: [], attachments: [] }];
  if (at >= ANSWERED) items.push({ kind: "reply", id: 2, agent: "claude", text: told.answer, at_ms: now, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
  if (at >= ASKED_AGAIN) items.push({ kind: "user", id: 3, text: told.follow, at_ms: now, mentions: [], attachments: [] });
  if (at >= CONFIRM) items.push({ kind: "ask", id: 4, question: told.confirm, choices: told.choices, session: null, at_ms: now, answer: at >= ALLOWED ? { choice: 0, text: told.choices[0]!, at_ms: now, message: 5 } : null, screen: "scene" });
  if (at >= ALLOWED) items.push({ kind: "user", id: 5, text: told.choices[0]!, at_ms: now, mentions: [], attachments: [] });
  if (at >= DONE) items.push({ kind: "reply", id: 6, agent: "claude", text: told.sent, at_ms: now, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
  const stage = at >= DONE ? "done" : at >= ALLOWED ? "sending" : at >= CONFIRM ? "confirm" : at >= ASKED_AGAIN ? "filling" : at >= ANSWERED ? "answered" : "thinking";
  return (
    <div className="flex flex-col justify-end overflow-hidden px-xs pt-sm pb-xs" style={{ maxHeight: TALK_HEIGHT }} data-scene-talk={stage}>
      <div className="shrink-0" data-scene-rows="true">
        <DeskChat size="window" items={items} named={named} jobs={{}} agents={[]} live={working ? NOTHING_YET : null} working={working ? { phase: "thinking", since: null } : null} {...SILENT} />
      </div>
    </div>
  );
}

/** The most of the conversation the small window shows over the desk Hide before it scrolls, in CSS px: its newest part stays in sight under the menu bar. */
const TALK_HEIGHT = 330;
