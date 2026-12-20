// What's new scene for Hide & Peek (Labs; docs/ui-behavior/ask-hotkey.md): from whatever apps are open, the shortcut
// calls Hide. A desktop stands with its menu bar and three everyday apps open on it, a calendar, a browser on a weather
// page and a messenger's group chat in front, with the desk Hide at the bottom right. The chord is pressed: the small
// window unfolds over the desk Hide with the keyboard in its box, and as the pointer goes from app to app the window under
// it wears the pick's lime ring and the label beside the pointer shows Hide's face with that app's icon and name. A click
// on the messenger picks it whole: its edge stays lime, the label says `<앱> · 고름` and the box's chip `<앱> · 앱 전체`.
// The question is typed and sent: the pick ends, the overlay goes, and the bot answers in the small window. The small
// window is the page's own parts at their real size (`AskCard`, `AskHead`, `AskBox`, `AttachButton`, `DeskChat` at the
// window's size); the overlay's ring, picked edge and label are drawn as `desktop/static/pick.css` draws them, from the
// same tokens. The apps are generic lookalikes in Hide's own tokens with plain names, never a real product's name, mark
// or look; the apps, the chat, the question and the answer are examples, never the operator's.

import { CloudIcon, CloudRainIcon, CloudSunIcon, SunIcon } from "lucide-react";
import { useMemo, type ReactNode } from "react";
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
export const HIDE_PEEK_LOOP_MS = 10_000;
/** The chord is pressed over the browser: the overlay comes up and the small window unfolds over the desk Hide. */
const PRESSED = 800;
/** The pointer goes to the calendar, and the ring with it. */
const OVER_CALENDAR = 1_600;
/** The pointer goes to the messenger's chat. */
const OVER_MESSENGER = 2_400;
/** A click: the messenger is the pick, whole, its chip in the box. */
const PICKED = 3_200;
/** The question is typed, a few letters at a time. */
const TYPING = 3_600;
const TYPED = 5_000;
/** Sent: the pick ends, the overlay goes, the bot thinks. */
const SENT = 5_400;
/** The bot answers. */
const ANSWERED = 6_800;
/** The moment a still picture shows: the messenger asked about, answered in the small window beside the open apps. */
export const HIDE_PEEK_STILL_MS = 8_600;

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
type Word = "messenger" | "calendar" | "browser" | "group" | "friend1" | "friend2" | "said1" | "said2" | "said3" | "said4" | "question" | "title" | "answer" | "page" | "weather" | "month" | "event";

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
    v: 2, kind: "window", unit: "point", capturedAt: 0, readAt: 0, app: { name: names.messenger, pid: 1 },
    window: { id: "w1", title: group, bounds: [WINDOWS.messenger.left, WINDOWS.messenger.top, WINDOWS.messenger.width, WINDOWS.messenger.height], frame: "visible", url: null }, focus: null,
    pieces: chat.map(({ from, text }) => ({ role: "text", text: from ? `${from}: ${text}` : text, depth: 0, bounds: null, visible: true })),
    elements: [], image: null,
    completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "failed" },
  };
  return {
    names, group, chat, bundle, question: key("question"), title: key("title"), answer: key("answer"),
    page: key("page"), weather: key("weather"), month: key("month"), event: key("event"),
    picked: t("ask.target.window", { app: names.messenger }), pickedLabel: `${names.messenger} · ${t("native.pick.picked")}`,
    menus: [t("native.menu.file"), t("native.menu.edit"), t("native.menu.view"), t("native.menu.window"), t("native.menu.help")],
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= ANSWERED) return "answered";
  if (at >= SENT) return "sent";
  if (at >= TYPING) return "typing";
  if (at >= PICKED) return "picked";
  if (at >= OVER_MESSENGER) return "over-messenger";
  if (at >= OVER_CALENDAR) return "over-calendar";
  if (at >= PRESSED) return "pressed";
  return "desktop";
}

/** The app the pointer is over while the overlay is up, before the click. */
function overAt(at: number): AppName {
  if (at >= OVER_MESSENGER) return "messenger";
  if (at >= OVER_CALENDAR) return "calendar";
  return "browser";
}

/** Where the pointer stands at `at`, in the stage's px: on the browser's page, on the calendar where it shows, then on the chat. */
const POINTS: Record<AppName, { left: number; top: number }> = {
  browser: { left: 560, top: 210 },
  calendar: { left: 380, top: 160 },
  messenger: { left: 120, top: 290 },
};
function pointerAt(at: number): PointerPlace {
  const point = POINTS[at < PRESSED ? "browser" : overAt(at)];
  return { left: (point.left / STAGE.width) * 100, top: (point.top / STAGE.height) * 100 };
}

const percent = (rect: Rect) => ({ left: `${(rect.left / STAGE.width) * 100}%`, top: `${(rect.top / STAGE.height) * 100}%`, width: `${(rect.width / STAGE.width) * 100}%`, height: `${(rect.height / STAGE.height) * 100}%` });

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
  const picking = at >= PRESSED && at < SENT;
  const picked = at >= PICKED && at < SENT;
  const over = overAt(at);
  const ringed = picking && !picked ? over : null;
  const pointer = pointerAt(at);
  const share = Math.min(1, (at - TYPING) / (TYPED - TYPING));
  const draft = at >= TYPING && at < SENT ? told.question.slice(0, Math.ceil(told.question.length * share)) : "";
  const update: AskPicked | null = picked ? { session: "scene", pick: 1, picking: true, folded: false, state: "ready", target: { kind: "window", app: told.names.messenger, title: told.group }, icon: icons.messenger, preview: null, maxHeight: ASK_WINDOW.maxHeight, tail: null, height: null, bundle: told.bundle, failure: null } : null;
  return (
    <div className={cn("hide-peek-desktop relative overflow-hidden text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-peek" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{PICK_CSS}</style>
      <MenuBar told={told} />
      <AppWindow app="calendar" title={told.names.calendar} icon={icons.calendar}><CalendarPage told={told} /></AppWindow>
      <AppWindow app="browser" title={told.page} icon={icons.browser}><WeatherPage told={told} /></AppWindow>
      <AppWindow app="messenger" title={told.names.messenger} icon={icons.messenger} front><ChatPage told={told} /></AppWindow>
      {/* The overlay over every app: the ring of the window under the pointer, then the picked window's edge. */}
      {ringed ? <span key={ringed} className="wns-fade hide-peek-ring pointer-events-none absolute rounded-lg" style={percent(WINDOWS[ringed])} data-scene-ring={ringed} /> : null}
      {picked ? <span className="hide-peek-picked pointer-events-none absolute rounded-lg" style={percent(WINDOWS.messenger)} data-scene-picked="messenger" /> : null}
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
      {picking ? <PickLabel place={pointer} named={picked ? told.pickedLabel : told.names[over]} icon={icons[over]} picked={picked} /> : null}
      {at >= PRESSED && at < OVER_CALENDAR ? (
        <div className="wns-pop absolute inset-x-0 top-xxxl flex justify-center">
          <Kbd className="bg-popover px-md py-xs text-subhead shadow-overlay" data-scene-chord="true">{chord}</Kbd>
        </div>
      ) : null}
      <ScenePointer left={pointer.left} top={pointer.top} shown={at < SENT} pressed={at >= PICKED && at < PICKED + 400} />
    </div>
  );
}

/**
 * The desktop's ground, a soft wash of the theme's own colours over the work area's ground, and its menu bar; and the
 * overlay's marks as `desktop/static/pick.css` draws them: the window under the pointer ringed in lime with a soft glow,
 * and the picked window's lime edge.
 */
const PICK_CSS = `
[data-whats-new-scene="hide-peek"].hide-peek-desktop { background: radial-gradient(circle at 15% 0%, color-mix(in srgb, var(--primary) 16%, transparent), transparent 55%), radial-gradient(circle at 90% 100%, color-mix(in srgb, var(--agent-working) 22%, transparent), transparent 60%), var(--pane-canvas); }
[data-whats-new-scene="hide-peek"] .hide-peek-menubar { background: color-mix(in srgb, var(--popover) 72%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-ring { border: var(--size-selected-edge) solid var(--primary); box-shadow: 0 0 var(--spacing-md) color-mix(in srgb, var(--primary) 45%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-picked { border: var(--size-selected-edge) solid var(--primary); }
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
function ChatPage({ told }: { told: Story }) {
  return (
    <>
      <div className="flex h-(--size-control-lg) shrink-0 items-center gap-sm border-b border-border px-md">
        <span className="flex size-(--size-control-sm) items-center justify-center rounded-full bg-face-tile text-caption font-semibold text-subtle-foreground">{Array.from(told.group)[0]}</span>
        <span className="truncate text-body font-semibold">{told.group}</span>
      </div>
      <div className="flex flex-1 flex-col justify-end gap-sm px-md pb-md" data-scene-chat="true">
        {told.chat.map(({ from, text }) => (from ? (
          <span key={text} className="flex flex-col items-start gap-xxs">
            <span className="text-micro text-muted-foreground">{from}</span>
            <span className="max-w-[85%] break-keep rounded-lg bg-secondary px-md py-xs text-body">{text}</span>
          </span>
        ) : (
          <span key={text} className="max-w-[85%] self-end break-keep rounded-lg bg-accent px-md py-xs text-body">{text}</span>
        )))}
      </div>
      <div className="mx-sm mb-sm h-(--size-control) shrink-0 rounded-full border border-border" />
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

/** The label beside the pointer while the overlay is up: Hide's face with the app's icon and name, in the pick's colour over the picked window. */
function PickLabel({ place, named, icon, picked }: { place: PointerPlace; named: string; icon: string; picked: boolean }) {
  return (
    <span className={cn("wns-glide pointer-events-none absolute z-10 mt-lg ml-lg flex items-center gap-sm rounded-full p-xs text-caption font-medium shadow-raised", picked ? "bg-primary text-primary-foreground" : "bg-popover ring-1 ring-border")} style={{ left: `${place.left}%`, top: `${place.top}%` }} data-scene-label={named}>
      <HideBotFace className="rounded-full" />
      <img src={icon} alt="" className="size-(--size-icon)" />
      <span className="whitespace-nowrap pr-xs">{named}</span>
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

/** The conversation in the small window: the question under the app it was asked over, the bot thinking, then its answer. */
function Talk({ told, at }: { told: Story; at: number }) {
  const now = useMemo(() => Date.now(), []);
  const named = useMemo(() => new Map([[1, told.picked]]), [told.picked]);
  const thinking = at < ANSWERED;
  const items: DeskItem[] = [{ kind: "user", id: 1, text: told.question, at_ms: now, mentions: [], attachments: [] }];
  if (!thinking) items.push({ kind: "reply", id: 2, agent: "claude", text: told.answer, at_ms: now, state: "done", thought_ms: null, mentions: [], missions: [] });
  return (
    <div className="px-xs pt-sm pb-xs" data-scene-talk={thinking ? "thinking" : "answered"}>
      <DeskChat size="window" items={items} named={named} jobs={{}} agents={[]} live={thinking ? NOTHING_YET : null} working={thinking ? { phase: "thinking", since: null } : null} {...SILENT} />
    </div>
  );
}
