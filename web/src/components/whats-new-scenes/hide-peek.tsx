// What's new scene for Hide & Peek (Labs; docs/ui-behavior/ask-hotkey.md): from another app, the shortcut calls Hide. A
// messenger's window stands on the desktop with the desk Hide at its bottom right. The chord is pressed: the window
// under the pointer wears the pick's lime ring, the label beside the pointer shows Hide's face and the app's icon and
// name, and the small window unfolds over the desk Hide with the keyboard in its box. A drag over the chat marks a
// region, drawn live with its size and the rest dimmed, and once let go it is the box's chip (`<앱> · 고른 영역`). The
// question is typed and sent: the pick ends, the overlay goes, and the bot answers in the small window. The small
// window is the page's own parts at their real size (`AskCard`, `AskHead`, `AskBox`, `AttachButton`, `DeskChat` at the
// window's size); the overlay's ring, label and drag are drawn as `desktop/static/pick.css` draws them, from the same
// tokens. The app, the chat, the question and the answer are examples, never the operator's.

import { useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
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
export const HIDE_PEEK_LOOP_MS = 9_500;
/** The chord is pressed: the overlay comes up and the small window unfolds over the desk Hide. */
const PRESSED = 800;
/** The pointer goes to where the drag begins. */
const TO_DRAG = 1_600;
/** The drag begins, and runs to its far corner. */
const DRAGGING = 2_200;
/** Let go: the region is the pick, its chip in the box. */
const PICKED = 3_000;
/** The question is typed, a few letters at a time. */
const TYPING = 3_400;
const TYPED = 4_800;
/** Sent: the pick ends, the overlay goes, the bot thinks. */
const SENT = 5_200;
/** The bot answers. */
const ANSWERED = 6_600;
/** The moment a still picture shows: the region asked about, answered in the small window. */
export const HIDE_PEEK_STILL_MS = 8_000;

/** The stage's real size in CSS px (760 by 620, `STAGE_SHAPE`), which the drag's size tag counts in. */
const STAGE = { width: 760, height: 620 };
/** The desk Hide, 56 DIPs, 24 in from the work area's bottom right. */
const DESK_HIDE = { size: 56, inset: 24 };

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
type Rect = { left: number; top: number; width: number; height: number };

const noop = () => undefined;
const SILENT: DeskChatActions = {
  onOpen: noop, onAnswer: noop, onCancel: noop, onRequeue: noop, onRetry: noop, onMission: noop,
  onAsk: () => Promise.resolve(false), onCopy: () => Promise.resolve(false), onMention: noop,
};
const NOTHING_YET = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/** The scene's app, its chat, the question and the answer in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const lines = [t("whatsNewScene.hidePeek.said1"), t("whatsNewScene.hidePeek.said2"), t("whatsNewScene.hidePeek.said3")];
  const app = t("whatsNewScene.hidePeek.app");
  const contact = t("whatsNewScene.hidePeek.contact");
  const bundle: AskBundle = {
    v: 2, kind: "region", unit: "point", capturedAt: 0, readAt: 0, app: { name: app, pid: 1 }, window: { id: "w1", title: contact, bounds: [0, 0, 330, 400], frame: "visible", url: null }, focus: null,
    pieces: lines.map((text) => ({ role: "text", text, depth: 0, bounds: null, visible: true })),
    elements: [], region: { screen: [0, 0, 250, 140], window: [0, 0, 250, 140] }, image: null,
    completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "failed" },
  };
  return {
    app, contact, lines, question: t("whatsNewScene.hidePeek.question"), title: t("whatsNewScene.hidePeek.title"),
    answer: t("whatsNewScene.hidePeek.answer"), picked: t("ask.target.region", { app }), bundle,
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= ANSWERED) return "answered";
  if (at >= SENT) return "sent";
  if (at >= TYPING) return "typing";
  if (at >= PICKED) return "picked";
  if (at >= DRAGGING) return "dragging";
  if (at >= PRESSED) return "pressed";
  return "still";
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
  const icon = useAppIcon();
  const scene = useRef<HTMLDivElement>(null);
  const region = useRegion(scene, at);
  const picking = at >= PRESSED && at < SENT;
  const dragging = at >= DRAGGING && at < PICKED;
  const picked = at >= PICKED && at < SENT;
  const pointer = pointerAt(at, region);
  const share = Math.min(1, (at - TYPING) / (TYPED - TYPING));
  const draft = at >= TYPING && at < SENT ? told.question.slice(0, Math.ceil(told.question.length * share)) : "";
  const update: AskPicked | null = picked ? { session: "scene", pick: 1, picking: true, folded: false, state: "ready", target: { kind: "region", app: told.app, title: "" }, icon, preview: null, maxHeight: ASK_WINDOW.maxHeight, tail: null, height: null, bundle: told.bundle, failure: null } : null;
  // The drag's rectangle grows from its first corner with the pointer, both gliding the same way (`wns-glide`).
  const drawn = at >= DRAGGING + 100 ? region : { ...region, width: 0, height: 0 };
  return (
    <div ref={scene} className={cn("relative overflow-hidden bg-pane-canvas text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-peek" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{PICK_CSS}</style>
      <AppWindow told={told} icon={icon} ringed={picking && !dragging && !picked} />
      {/* While a drag runs, what lies outside it dims and its size stands beside it; let go, the region keeps a dashed edge and its tag. */}
      {dragging ? (
        <span className="wns-glide wns-fade hide-peek-drag pointer-events-none absolute" style={percent(drawn)} data-scene-drag="true">
          <span className="absolute right-0 bottom-full mb-xs flex h-(--size-control-sm) items-center whitespace-nowrap rounded-xs border border-border bg-popover px-sm text-micro font-medium tabular-nums shadow-raised">{`${Math.round((region.width / 100) * STAGE.width)} × ${Math.round((region.height / 100) * STAGE.height)}`}</span>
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
      {picking ? <PickLabel place={pointer} named={dragging ? null : told.app} icon={icon} /> : null}
      {at >= PRESSED && at < TO_DRAG ? (
        <div className="wns-pop absolute inset-x-0 top-md flex justify-center">
          <Kbd className="px-md py-xs text-subhead shadow-overlay" data-scene-chord="true">{chord}</Kbd>
        </div>
      ) : null}
      <ScenePointer left={pointer.left} top={pointer.top} shown={at < SENT} pressed={at >= DRAGGING && at < DRAGGING + 400} />
    </div>
  );
}

/**
 * The overlay's marks as `desktop/static/pick.css` draws them: the window under the pointer ringed in lime with a soft
 * glow, a running drag's edge with what lies outside it dimmed to about a fifth (`--pick-drag-dim`), and a picked
 * region's dashed edge.
 */
const PICK_CSS = `
[data-whats-new-scene="hide-peek"] .hide-peek-ring { box-shadow: 0 0 0 var(--size-selected-edge) var(--primary), 0 0 var(--spacing-md) color-mix(in srgb, var(--primary) 45%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-drag { border: var(--size-selected-edge) solid var(--primary); box-shadow: 0 0 0 100vmax color-mix(in srgb, var(--scrim) 62%, transparent); }
[data-whats-new-scene="hide-peek"] .hide-peek-region { border: var(--size-selected-edge) dashed var(--primary); }
`;

/** Where the pointer stands at `at`: over the chat, then at the region's first corner, dragged to its far one, then back inside the app clear of the small window. */
function pointerAt(at: number, region: Rect): PointerPlace {
  if (at < TO_DRAG) return { left: 30, top: 50 };
  if (at < DRAGGING + 100) return { left: region.left, top: region.top };
  if (at < PICKED + 200) return { left: region.left + region.width, top: region.top + region.height };
  return { left: 14, top: 60 };
}

const percent = (rect: Rect) => ({ left: `${rect.left}%`, top: `${rect.top}%`, width: `${rect.width}%`, height: `${rect.height}%` });

/** Where the region stands, in percent of the scene: around the chat's lines, a little outside them; a still picture in a test has no layout. */
function useRegion(scene: RefObject<HTMLElement | null>, at: number): Rect {
  const [rect, setRect] = useState<Rect>({ left: 6, top: 30, width: 34, height: 24 });
  useLayoutEffect(() => {
    const root = scene.current?.getBoundingClientRect();
    const talk = scene.current?.querySelector("[data-scene-chat]")?.getBoundingClientRect();
    if (!root || !talk || root.width === 0 || root.height === 0 || talk.width === 0) return;
    const pad = 8;
    const next = { left: ((talk.left - pad - root.left) / root.width) * 100, top: ((talk.top - pad - root.top) / root.height) * 100, width: ((talk.width + pad * 2) / root.width) * 100, height: ((talk.height + pad * 2) / root.height) * 100 };
    setRect((was) => (Math.abs(was.left - next.left) + Math.abs(was.top - next.top) + Math.abs(was.width - next.width) + Math.abs(was.height - next.height) < 0.5 ? was : next));
  }, [scene, at]);
  return rect;
}

/** The picked app's icon as the system would hand it over, an example mark drawn in the theme's own colours. */
function useAppIcon(): string {
  return useMemo(() => {
    const style = getComputedStyle(document.documentElement);
    const color = (name: string) => style.getPropertyValue(name).trim() || "currentColor";
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${color("--agent-working")}"/><path d="M9 11a3 3 0 0 1 3-3h8a3 3 0 0 1 3 3v6a3 3 0 0 1-3 3h-5l-4 3v-3a3 3 0 0 1-2-3z" fill="${color("--primary-foreground")}"/></svg>`;
    return `data:image/svg+xml,${encodeURIComponent(svg)}`;
  }, []);
}

/** Another app's window: its title bar, its chat's name and three lines of the chat; while picking, the lime ring of the window under the pointer. */
function AppWindow({ told, icon, ringed }: { told: Story; icon: string; ringed: boolean }) {
  return (
    <div className={cn("absolute flex flex-col overflow-hidden rounded-lg border border-border bg-card", ringed ? "hide-peek-ring wns-fade" : "shadow-raised")} style={{ left: "3%", top: "8%", width: "43%", height: "62%" }} data-scene-app="true" data-scene-ringed={ringed ? "true" : "false"}>
      <div className="flex h-(--size-control) shrink-0 items-center gap-sm border-b border-border px-sm">
        <span className="flex gap-xs">{[0, 1, 2].map((dot) => <span key={dot} className="size-(--spacing-sm) rounded-full bg-border" />)}</span>
        <img src={icon} alt="" className="size-(--size-icon-sm)" />
        <span className="text-caption font-semibold">{told.app}</span>
      </div>
      <div className="flex h-(--size-control-lg) shrink-0 items-center gap-sm border-b border-border px-md">
        <span className="flex size-(--size-control-sm) items-center justify-center rounded-full bg-face-tile text-caption font-semibold text-subtle-foreground">{Array.from(told.contact)[0]}</span>
        <span className="text-body font-semibold">{told.contact}</span>
      </div>
      <div className="flex flex-1 flex-col justify-center px-md">
        <div className="flex flex-col gap-sm" data-scene-chat="true">
          {told.lines.map((line, index) => (
            <span key={line} className={cn("max-w-[80%] break-keep rounded-lg px-md py-xs text-body", index === 1 ? "self-end bg-accent" : "self-start bg-secondary")}>{line}</span>
          ))}
        </div>
      </div>
    </div>
  );
}

/** The label beside the pointer while the overlay is up: Hide's face, and over a window its app's icon and name; the face alone while a drag runs. */
function PickLabel({ place, named, icon }: { place: PointerPlace; named: string | null; icon: string }) {
  return (
    <span className="wns-glide pointer-events-none absolute z-10 mt-lg ml-lg flex items-center gap-sm rounded-full bg-popover p-xs text-caption font-medium shadow-raised ring-1 ring-border" style={{ left: `${place.left}%`, top: `${place.top}%` }} data-scene-label={named ?? "face"}>
      <HideBotFace className="rounded-full" />
      {named ? (
        <>
          <img src={icon} alt="" className="size-(--size-icon)" />
          <span className="pr-xs">{named}</span>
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

/** The conversation in the small window: the question under the region it was asked over, the bot thinking, then its answer. */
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
