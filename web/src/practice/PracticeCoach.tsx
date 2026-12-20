// The practice layer over the real shell: everything but the step's target
// dimmed, a ring around the target, a light bubble that says what happens, and
// the chapter's quest card. It reads the world and presses what the learner
// would press; the shell beneath answers the same way it answers the operator.

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { keySystem } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import { clientI18n } from "../i18n/translator";
import type { MessageKey } from "../i18n/catalogs";
import { commandLabel, fieldLabel, screenShortcuts } from "../shortcutLabels";
import { hostChord, isCycleCommand, releaseModifier, type CommandId } from "../shortcuts";
import { useShellStore } from "../store";
import { terminalFor, typeText } from "../terminals";
import { useUiStore, type Overlay } from "../ui";
import type { PracticeChapter, PracticeDrag, PracticeFieldKey, PracticeMenu, PracticePick, PracticeStep, PracticeTyping } from "./chapter";
import { FIRST_CHAPTER } from "./channel";
import { COACH_CSS } from "./coachStyle";
import type { CoreEvent, PracticeWorld } from "./world";
import { composingKey } from "../keys";

type Rect = { x: number; y: number; w: number; h: number };
type Point = { x: number; y: number };

/** `id`'s chord on this host with the operator's bindings, or null where the host has none (⌥1 in a browser tab). */
function chordOf(id: CommandId) {
  const { host, registry } = screenShortcuts(useShellStore.getState().rest?.ui_state);
  const command = registry.find((row) => row.id === id);
  return (command && hostChord(command, host)) ?? null;
}

/**
 * How much slower than its base times the coach plays what ⏎ does in the
 * learner's place, so a hand that moves and a screen that changes can be
 * followed. Every time below is a base time scaled by the pace the coach plays
 * at: this one for a step the learner asked for, 1 for the steps it replays on
 * its own (`이어서`, `이전`), which only bring the screen to where it was.
 */
const PACE = 2;

/** How long a held chord's switcher stays up before the coach lets go of its modifier, so the list is seen. */
const HOLD_MS = 700;
/** How long the hand points at what it is about to press, drag or open before it does. */
const POINT_MS = 250;
/** How long a step the coach performed stays once the world says it is done, so its result is seen before the next step. */
const SETTLE_MS = 1000;

/**
 * Presses `id`'s chord the way a keyboard would, so the shell's own listener
 * runs the command. A held chord (⌃⇥, ⌥⇥) moves when its modifier is let go,
 * so the coach lets go of it too.
 */
function pressCommand(id: CommandId, pace: number) {
  const chord = chordOf(id);
  if (!chord) throw new Error(`Practice step names ${id}, which this host has no chord for`);
  const key = chord.code.replace(/^Key|^Digit/, "");
  const target = document.activeElement ?? document.body;
  target.dispatchEvent(new KeyboardEvent("keydown", { key, code: chord.code, metaKey: !!chord.meta, altKey: !!chord.alt, shiftKey: !!chord.shift, ctrlKey: !!chord.ctrl, bubbles: true, cancelable: true }));
  const release = isCycleCommand(id) ? releaseModifier(chord) : null;
  if (!release) return;
  window.setTimeout(() => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent("keyup", { key: release, bubbles: true, cancelable: true })), HOLD_MS * pace);
}

/**
 * Presses the middle of what `selector` marks as a hand would, on whatever is
 * drawn there: a terminal hears presses, not clicks. The hand points there
 * first, and leaves once the press is seen.
 */
async function pressTarget(selector: string | undefined, pace: number, follow: (point: Point | null) => void): Promise<void> {
  const marked = selector ? document.querySelector<HTMLElement>(selector) : null;
  if (!marked) throw new Error(`Practice step target ${selector ?? "(none)"} is not on screen`);
  const at = middle(marked);
  follow(at);
  await pause(POINT_MS * pace);
  // The bubble may sit over the target; the press lands on the target's own topmost element there.
  pressAt(document.elementsFromPoint(at.x, at.y).find((hit) => marked.contains(hit)) ?? marked, at);
  window.setTimeout(() => follow(null), 250 * pace);
}

/** A card's text with the words between `**` marks in bold, so its few key words stand out. */
function Emphasis({ text }: { text: string }) {
  return <>{text.split("**").map((part, at) => (at % 2 ? <b key={at}>{part}</b> : part))}</>;
}

/** A hand's press on `element` at `point`: down, up, then the click. */
function pressAt(element: Element, point: Point) {
  const at = { bubbles: true, cancelable: true, composed: true, isPrimary: true, button: 0, detail: 1, clientX: point.x, clientY: point.y, pointerType: "mouse" };
  element.dispatchEvent(new PointerEvent("pointerdown", { ...at, buttons: 1 }));
  element.dispatchEvent(new MouseEvent("mousedown", { ...at, buttons: 1 }));
  element.dispatchEvent(new PointerEvent("pointerup", at));
  element.dispatchEvent(new MouseEvent("mouseup", at));
  element.dispatchEvent(new MouseEvent("click", at));
}

/** Drags a pane header onto another pane's edge as a hand would, so the shell's own drag runs the move; `follow` sees the pointer. */
function dragPane(drag: PracticeDrag, pace: number, follow: (point: Point | null) => void) {
  const header = document.querySelector<HTMLElement>(drag.from);
  const target = document.querySelector<HTMLElement>(drag.to);
  if (!header || !target) return;
  const from = header.getBoundingClientRect();
  const to = target.getBoundingClientRect();
  const start = { x: from.left + from.width * 0.35, y: from.top + from.height / 2 };
  const end = {
    x: drag.edge === "left" ? to.left + 18 : drag.edge === "right" ? to.right - 18 : to.left + to.width / 2,
    y: drag.edge === "up" ? to.top + 18 : drag.edge === "down" ? to.bottom - 18 : to.top + to.height / 2,
  };
  const pointer = (type: string, at: Point) => ({ bubbles: true, cancelable: true, pointerId: 41, isPrimary: true, button: 0, buttons: type === "pointerup" ? 0 : 1, clientX: at.x, clientY: at.y, pointerType: "mouse" });
  follow(start);
  header.dispatchEvent(new PointerEvent("pointerdown", pointer("pointerdown", start)));
  const began = performance.now();
  const glide = (now: number) => {
    const t = Math.min(1, (now - began) / (900 * pace));
    const eased = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    const at = { x: start.x + (end.x - start.x) * eased, y: start.y + (end.y - start.y) * eased };
    follow(at);
    window.dispatchEvent(new PointerEvent("pointermove", pointer("pointermove", at)));
    if (t < 1) return void requestAnimationFrame(glide);
    window.setTimeout(() => {
      window.dispatchEvent(new PointerEvent("pointerup", pointer("pointerup", end)));
      // A mouse released after a drag also clicks; the shell swallows that click (`suppressDragClick`), and left waiting it would eat the learner's next one.
      window.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, clientX: end.x, clientY: end.y }));
      window.setTimeout(() => follow(null), 250 * pace);
    }, 350 * pace);
  };
  window.setTimeout(() => requestAnimationFrame(glide), POINT_MS * pace);
}

/** How long typed words stay in the prompt before ⏎ sends them, so the learner reads what was said. */
const READ_MS = 700;
/** How long each letter typed into a field waits, so the field is seen answering as it is typed. */
const LETTER_MS = 90;
/** The longest a field's words take to type at the learner's pace: a long sentence types faster, never past this. */
const TYPING_MS = 3_000;

/**
 * Types `typing.text` as the learner would, where they have written nothing.
 * Into a pane: the terminal takes the words, after ⌃U clears the prompt, then ⏎;
 * a practice terminal reaches no program. Into a field: letter by letter, in
 * place of what it held, each letter an input the field's own handler hears.
 */
function typeInto(typing: PracticeTyping, pace: number): Promise<void> {
  if ("input" in typing) return typeInField(typing.input, typedText(typing), pace);
  if (!terminalFor(typing.pane)) throw new Error(`Practice step types into ${typing.pane}, which has no terminal on screen`);
  typeText(typing.pane, `\x15${typedText(typing)}`);
  return new Promise((resolve) => window.setTimeout(() => {
    typeText(typing.pane, "\r");
    resolve();
  }, READ_MS * pace));
}

/**
 * Presses a box's own chord as the learner would: the step's words go into the field `chord.input` marks when it holds
 * none, and after a moment there the field modifier with the key, which the box's own handler hears.
 */
async function pressFieldKey(chord: PracticeFieldKey, pace: number): Promise<void> {
  const field = document.querySelector<HTMLElement>(chord.input);
  if (!field) throw new Error(`Practice step presses a key in ${chord.input}, which is not on screen`);
  if (chord.words && !fieldText(field).trim()) await typeInField(chord.input, clientI18n.t(chord.words as MessageKey) as string, pace);
  field.focus();
  await pause(READ_MS * pace);
  const mac = keySystem() === "mac";
  field.dispatchEvent(new KeyboardEvent("keydown", { key: chord.key, code: chord.key, metaKey: mac, ctrlKey: !mac, bubbles: true, cancelable: true }));
}

/** The words a step types: its text, or its catalog key read in the learner's language. */
function typedText(typing: PracticeTyping): string {
  return "words" in typing ? (clientI18n.t(typing.words as MessageKey) as string) : typing.text;
}

/** The words a field holds: an input's or a textarea's value, or the text of a box written in place (Hide Bot's). */
function fieldText(field: Element | null): string {
  return field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement ? field.value : (field?.textContent ?? "");
}

async function typeInField(selector: string, text: string, pace: number): Promise<void> {
  const field = document.querySelector<HTMLElement>(selector);
  if (!field) throw new Error(`Practice step types into ${selector}, which is not on screen`);
  // React reads an input's and a textarea's value through its own setter; a box written in place reads its text on input.
  const write = field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement
    ? (words: string) => Object.getOwnPropertyDescriptor(field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype, "value")!.set!.call(field, words)
    : (words: string) => { field.textContent = words; };
  field.focus();
  const letter = Math.min(LETTER_MS * pace, TYPING_MS / Math.max(1, text.length));
  for (let at = 0; at <= text.length; at += 1) {
    write(text.slice(0, at));
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await pause(letter);
  }
}

/** What the learner has written into `pane`'s prompt and not sent, as its world keeps it. */
function promptWords(world: PracticeWorld<unknown>, model: unknown, pane: string): string {
  if (!world.prompt) throw new Error(`Practice step types into ${pane}, but its world keeps no prompt`);
  return world.prompt(model, pane).trim();
}

const middle = (element: Element): Point => {
  const box = element.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
};

/** The element `selector` marks once it is on screen, or null after `ms`; a menu draws its items a frame or two after it opens. */
function appeared(selector: string, ms: number): Promise<HTMLElement | null> {
  const began = performance.now();
  return new Promise((resolve) => requestAnimationFrame(function look() {
    const found = document.querySelector<HTMLElement>(selector);
    if (found || performance.now() - began > ms) return resolve(found);
    requestAnimationFrame(look);
  }));
}

/** How many times a submenu is pressed before the step gives up: a pointer resting over the menu can close a submenu as it opens. */
const SUBMENU_PRESSES = 3;

/** Moves the hand from `from` to `to` over `ms`, eased, and resolves where it stops. */
function glide(from: Point, to: Point, ms: number, follow: (point: Point | null) => void): Promise<Point> {
  const began = performance.now();
  return new Promise((resolve) => requestAnimationFrame(function step(now) {
    const t = Math.min(1, (now - began) / ms);
    const eased = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    follow({ x: from.x + (to.x - from.x) * eased, y: from.y + (to.y - from.y) * eased });
    if (t < 1) requestAnimationFrame(step);
    else resolve(to);
  }));
}

const pause = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

/**
 * Opens what `menu.at` marks as a hand would, so the shell opens its own menu
 * or list: right-clicking it (`menu`) or pressing it (`press`), then presses
 * each of `menu.path` in turn.
 */
async function chooseFromMenu(menu: PracticeMenu | PracticePick, open: "menu" | "press", pace: number, follow: (point: Point | null) => void): Promise<void> {
  const marked = document.querySelector<HTMLElement>(menu.at);
  if (!marked) throw new Error(`Practice menu target ${menu.at} is not on screen`);
  let hand = middle(marked);
  follow(hand);
  await pause(POINT_MS * pace);
  const element = document.elementsFromPoint(hand.x, hand.y).find((hit) => marked.contains(hit)) ?? marked;
  // A list the learner opened already is chosen from as it is: pressing its control again would close it.
  if (open === "press") {
    if (!menu.path[0] || !document.querySelector(menu.path[0])) pressAt(element, hand);
  } else element.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, composed: true, button: 2, buttons: 2, clientX: hand.x, clientY: hand.y }));
  for (const [at, selector] of menu.path.entries()) {
    const item = await appeared(selector, 3000);
    if (!item) throw new Error(`Practice menu item ${selector} never appeared`);
    await pause(300 * pace);
    hand = await glide(hand, middle(item), 450 * pace, follow);
    await pause(200 * pace);
    const after = menu.path[at + 1];
    for (let press = 0; ; press += 1) {
      // The menu may have drawn the item again since it was found; press the one on screen.
      (document.querySelector<HTMLElement>(selector) ?? item).click();
      if (!after || (await appeared(after, 800))) break;
      if (press + 1 === SUBMENU_PRESSES) throw new Error(`Practice menu item ${selector} opened no ${after}`);
    }
  }
  // The step is done once the last item is pressed; the hand leaves on its own, so the next ⏎ is not held back.
  window.setTimeout(() => follow(null), 250 * pace);
}

/** The first words `element` shows: a row's title before its subtitle, a card's heading. */
function firstWords(element: Element): Text | null {
  const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT, { acceptNode: (node) => (node.textContent?.trim() ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP) });
  return walker.nextNode() as Text | null;
}

/**
 * Where the `예시` mark of each element `selector` matches goes: just past the
 * end of the first words it shows, so it covers none of them, and never past
 * the element's own right edge (`reach`, the mark's width from where it is
 * put), so it covers nothing beside the element either.
 */
function examplesOf(selectors: readonly string[] | undefined, reach: number): Point[] {
  return (selectors ?? []).flatMap((selector) => [...document.querySelectorAll(selector)].flatMap((element) => {
    const words = firstWords(element);
    if (!words) return [];
    const range = document.createRange();
    range.selectNodeContents(words);
    const end = [...range.getClientRects()].filter((box) => box.width && box.height).at(-1);
    if (!end) return [];
    return [{ x: Math.min(end.right, element.getBoundingClientRect().right - reach), y: end.top + end.height / 2 }];
  }));
}

/** How far a drawn `예시` mark reaches right of the point it is put at; none is drawn yet before the first. */
function markReach(): number {
  const mark = document.querySelector<HTMLElement>("[data-practice-example]");
  return mark ? mark.getBoundingClientRect().right - parseFloat(mark.style.left) : 0;
}

/** One box around every element `selector` matches. */
function rectOf(selector: string | null | undefined): Rect | null {
  const elements = selector ? [...document.querySelectorAll(selector)] : [];
  const boxes = elements.map((element) => element.getBoundingClientRect()).filter((box) => box.width && box.height);
  if (!boxes.length) return null;
  const x = Math.min(...boxes.map((box) => box.left));
  const y = Math.min(...boxes.map((box) => box.top));
  return { x, y, w: Math.max(...boxes.map((box) => box.right)) - x, h: Math.max(...boxes.map((box) => box.bottom)) - y };
}

const same = (a: Rect | null, b: Rect | null) => a === b || (!!a && !!b && Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5 && Math.abs(a.w - b.w) < 0.5 && Math.abs(a.h - b.h) < 0.5);

const MODIFIERS = "⇧⌘⌥⌃";

/** A chord label as keycaps: "⇧⌘B" as ⇧ ⌘ B, "Ctrl+Shift+B" as Ctrl Shift B. */
export function keyParts(label: string): string[] {
  if (label.includes("+")) return label.split("+");
  return [...label].reduce<string[]>((parts, glyph) => {
    const last = parts[parts.length - 1];
    if (!MODIFIERS.includes(glyph) && last !== undefined && !MODIFIERS.includes(last)) parts[parts.length - 1] = last + glyph;
    else parts.push(glyph);
    return parts;
  }, []);
}

function Keys({ id }: { id: CommandId }) {
  return <span className="pc-keys">{keyParts(commandLabel(id)).map((part, index) => <span key={index} className="pc-kc">{part}</span>)}</span>;
}

/** A sentence with the command's keycaps, or a field's own chord's (`label`), where the catalog puts `{{keys}}`. */
function WithKeys({ text, id, label }: { text: string; id?: CommandId; label?: string }) {
  const [before, after] = text.split(KEYS_MARK);
  const keys = id ? <Keys id={id} /> : <span className="pc-keys">{keyParts(label ?? "").map((part, index) => <span key={index} className="pc-kc">{part}</span>)}</span>;
  return <>{before}{keys}{after}</>;
}
const KEYS_MARK = "\u0001";

/** The shell's own layers over the screen while they are open: a palette and a held chord's switcher. */
const SHELL_LAYERS = '[data-palette], [data-slot="cycle-overlay"]';
/** The shell's right-click menus while one is open: the bubble moves beside one it would cover. */
const OPEN_MENUS = '[role="menu"]';
/** Whether a palette the shell opened is up; Settings is a page the guide walks through, so it keeps its bubble, button and keys there. */
const paletteOpen = (overlay: Overlay) => overlay !== "none" && overlay !== "settings";
const shellLayerOpen = (state: ReturnType<typeof useUiStore.getState>) => paletteOpen(state.overlay) || state.cycle !== null;

/** The palette field a step types into, or null for a step that types nowhere or into a terminal. */
function fieldOfStep(step: PracticeStep): string | null {
  return step.gesture && "type" in step.gesture && "input" in step.gesture.type ? step.gesture.type.input : null;
}

/** Whether the field `selector` marks is on screen and holds words: then ⏎ there is the palette's, which opens the row it highlights. */
const fieldFilled = (selector: string | null) => !!selector && !!fieldText(document.querySelector(selector)).trim();

/** Whether the field `selector` marks holds all the words `step` types into it. */
function wordsIn(selector: string, step: PracticeStep): boolean {
  const words = step.gesture && "type" in step.gesture && "input" in step.gesture.type ? typedText(step.gesture.type) : "";
  return fieldText(document.querySelector(selector)) === words;
}

const ZONES = [
  { selector: "[data-sidebar-box]", key: "view" },
  { selector: "[data-agent-area]", key: "work" },
  // The rail that picks the lane's tool.
  { selector: "[data-tool-rail]", key: "project" },
] as const;

type Props = {
  chapter: PracticeChapter;
  model: unknown;
  next: PracticeChapter | null;
  /** Steps before this one are played again by the coach itself, the way ⏎ plays them. */
  resume: number;
  onStep: (step: number, finished: boolean) => void;
  /** Tells the world a step that names an event (`enter`) has come up. */
  onEnter: (event: CoreEvent) => void;
  onNext: () => void;
  onRestart: () => void;
  /** Starts the chapter over and plays it again up to `step`, where the learner stands at its start. */
  onRewind: (step: number) => void;
  onHub: () => void;
  /** Leaves the practice for the real Hide. */
  onLeave: () => void;
};

/** How long the coach waits before playing the next step it replays, so the learner sees where they are going. */
const REPLAY_MS = 120;

/**
 * A step that types into a field and waits for nothing else, such as a dialog's name or Hide Bot's box, whose words the
 * world never sees: it is done once the field holds all of them.
 */
const typesOnly = (step: PracticeStep) => !step.done && !step.shown && fieldOfStep(step) !== null;

/** Whether a step waits for something to happen, rather than being a look the learner presses on from. */
const acts = (step: PracticeStep) => !!(step.done || step.shown) || typesOnly(step);

export function PracticeCoach({ chapter, model, next, resume, onStep, onEnter, onNext, onRestart, onRewind, onHub, onLeave }: Props) {
  const { t } = useInterfaceTranslation();
  const say = (key: string, values?: Record<string, unknown>) => t(key as MessageKey, values as never) as string;
  const [index, setIndex] = useState(0);
  // Past the last step the chapter is over: the end card says so before the next chapter starts.
  const [ended, setEnded] = useState(false);
  const [flash, setFlash] = useState<string | null>(null);
  const [ring, setRing] = useState<Rect | null>(null);
  const [zones, setZones] = useState<(Rect | null)[]>([]);
  const [hand, setHand] = useState<Point | null>(null);
  const [examples, setExamples] = useState<Point[]>([]);
  // A palette (⌘P, ⌘K) or a held chord's switcher (⌃⇥) the shell opened is drawn in full: nothing the
  // coach points with (dim, zones, ring, chord, marks, hand) is drawn over it, and the bubble moves beside it.
  const palette = useUiStore(shellLayerOpen);
  const [layerBox, setLayerBox] = useState<Rect | null>(null);
  const step = chapter.steps[index]!;
  const field = fieldOfStep(step);
  // Whether the step's field holds words now, so the bubble says what ⏎ does there.
  const [filled, setFilled] = useState(false);
  const last = index === chapter.steps.length - 1;
  // A command the host has no chord for is taught by pressing what the step marks.
  const pressed = !!step.command && !chordOf(step.command);

  // The steps the coach replays were reached before; only a step past them is news.
  useEffect(() => {
    if (index >= resume) onStep(index, last);
  }, [index, last, onStep, resume]);

  // A world that moves on by itself starts from the step the learner is on, replayed steps included.
  useEffect(() => {
    if (step.enter) onEnter(step.enter);
  }, [onEnter, step]);

  // The model as it is now, for a press that reads it after this render.
  const current = useRef(model);
  current.current = model;

  // What ⏎ does is played at the learner's pace; the steps the coach replays on its own go at the quick one.
  const pace = index < resume ? 1 : PACE;
  // The step ⏎ performed, and the wait before the step after it while its result is seen.
  const performed = useRef<PracticeStep | null>(null);
  const settle = useRef<{ timer: number; move: () => void } | null>(null);
  const [settling, setSettling] = useState(false);
  /** Moves past `step` once it is done: at once when the learner did it, after a moment when ⏎ did it in their place. */
  const done = useCallback(() => {
    if (settle.current) return;
    const at = index;
    const move = () => {
      settle.current = null;
      performed.current = null;
      setSettling(false);
      if (last) setEnded(true);
      else setIndex((value) => (value === at ? value + 1 : value));
    };
    if (performed.current !== step || index < resume) return move();
    settle.current = { timer: window.setTimeout(move, SETTLE_MS * PACE), move };
    setSettling(true);
  }, [index, last, resume, step]);
  // A step that waits on the world's own beat stays once the beat came, its button turned to 다음, so what came is
  // seen before the bubble moves; the steps the coach replays on its own move on at once.
  const [over, setOver] = useState(false);
  useLayoutEffect(() => setOver(false), [index]);
  const finished = useCallback(() => (step.wait && index >= resume ? setOver(true) : done()), [done, index, resume, step]);
  // A step left another way (back, a restart) takes its wait with it.
  useEffect(() => () => {
    if (settle.current) window.clearTimeout(settle.current.timer);
    settle.current = null;
    setSettling(false);
  }, [index]);
  // A step the world can finish is done when the world says so, however the learner did it.
  const seen = useRef(model);
  useEffect(() => {
    if (seen.current === model) return;
    seen.current = model;
    // While a palette or a switcher the shell opened is up, the change came from its own keys, not the step's chord.
    if (step.command && !shellLayerOpen(useUiStore.getState())) setFlash(commandLabel(step.command));
    if (!step.done?.(model)) return;
    // A step done by what a palette showed waits for the palette to close; the effect below moves on then.
    if (step.afterClose && shellLayerOpen(useUiStore.getState())) setClosing(true);
    else finished();
  }, [finished, model, step]);
  const [closing, setClosing] = useState(false);
  useLayoutEffect(() => setClosing(false), [index]);
  useEffect(() => {
    if (!closing || palette) return;
    setClosing(false);
    finished();
  }, [closing, finished, palette]);
  // A step that opens on its scene keeps the guide out until the scene has been seen; a step the coach replays is no news.
  const [scene, setScene] = useState(false);
  useLayoutEffect(() => {
    if (!step.scene || index < resume) return setScene(false);
    setScene(true);
    const timer = window.setTimeout(() => setScene(false), step.scene);
    return () => window.clearTimeout(timer);
  }, [index, resume, step]);
  // A step that waits on the world's own beat is over at once when the beat came while an earlier step was up.
  useEffect(() => {
    if (step.wait && step.done?.(current.current)) finished();
  }, [finished, step]);
  useEffect(() => {
    if (!flash) return undefined;
    const timer = window.setTimeout(() => setFlash(null), 900);
    return () => window.clearTimeout(timer);
  }, [flash]);

  // The ring and the zones follow what they mark every frame: panes resize, buttons appear, tabs open.
  const bubble = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 340, h: 180 });
  useLayoutEffect(() => {
    let frame = requestAnimationFrame(function follow() {
      const marked = rectOf(step.target);
      setRing((before) => (same(before, marked) ? before : marked));
      if (step.shown ? rectOf(step.shown) : typesOnly(step) && wordsIn(fieldOfStep(step)!, step)) done();
      setZones((before) => {
        const now = step.zones ? ZONES.map((zone) => rectOf(zone.selector)) : [];
        return now.length === before.length && now.every((rect, at) => same(rect, before[at] ?? null)) ? before : now;
      });
      const marks = examplesOf(chapter.world.examples, markReach());
      setExamples((before) => (marks.length === before.length && marks.every((at, i) => Math.abs(at.x - before[i]!.x) < 0.5 && Math.abs(at.y - before[i]!.y) < 0.5) ? before : marks));
      // A right-click menu the learner opened is never under the bubble either.
      const covering = shellLayerOpen(useUiStore.getState()) ? rectOf(SHELL_LAYERS) : rectOf(OPEN_MENUS);
      setLayerBox((before) => (same(before, covering) ? before : covering));
      setFilled(fieldFilled(fieldOfStep(step)));
      const box = bubble.current;
      if (box) setSize((before) => (before.w === box.offsetWidth && before.h === box.offsetHeight ? before : { w: box.offsetWidth, h: box.offsetHeight }));
      frame = requestAnimationFrame(follow);
    });
    return () => cancelAnimationFrame(frame);
  }, [chapter.world.examples, done, step]);

  const advance = useCallback(() => {
    if (last) setEnded(true);
    else setIndex((value) => value + 1);
  }, [last]);
  const finish = useCallback(() => (next ? onNext() : onHub()), [next, onNext, onHub]);

  // A gesture that takes a while plays once: ⏎ pressed again on its step waits for it. The world
  // can finish the step before the gesture's last pause, and ⏎ on the step after is that step's.
  const playing = useRef<PracticeStep | null>(null);
  /** The step whose typed words its button sent, which ⏎ does not send again until the step comes up anew. */
  const sent = useRef<number | null>(null);
  useLayoutEffect(() => {
    sent.current = null;
  }, [index]);
  const play = useCallback((gesture: Promise<void>) => {
    const playedFor = step;
    playing.current = playedFor;
    void gesture.finally(() => {
      if (playing.current === playedFor) playing.current = null;
    });
  }, [step]);

  const perform = useCallback(() => {
    // ⏎ while a performed step's result is shown moves on without waiting out the rest.
    if (settle.current) return settle.current.move();
    // ⏎ over the scene brings the guide in, so the learner reads what the next ⏎ does before it does it.
    if (scene) return setScene(false);
    if (playing.current === step) return;
    if (step.wait) return over ? advance() : undefined;
    if (!acts(step)) return advance();
    // A control the step's press already opened is not pressed again while the step waits for what shows in it:
    // a second press would close it (the pane head's agent list before the next child has started).
    if (step.shown && step.target && document.querySelector(step.target)?.getAttribute("aria-expanded") === "true") return;
    performed.current = step;
    // A field the step types into is opened first by the step's command (⌘K, then the words) or by pressing what opens its dialog.
    if (step.gesture && "type" in step.gesture && "input" in step.gesture.type && !document.querySelector(step.gesture.type.input)) {
      if (step.command) return pressCommand(step.command, pace);
      if (step.gesture.type.open) return play(pressTarget(step.gesture.type.open, pace, setHand));
    }
    if (step.gesture && "type" in step.gesture) {
      const typing = step.gesture.type;
      // The learner's own words in a prompt are sent as they are, for the world to judge; the example goes only into an
      // empty one. A field that holds words never reaches here: ⏎ there is the palette's, and the palette hides the button.
      if ("pane" in typing && promptWords(chapter.world, current.current, typing.pane)) return typeText(typing.pane, "\r");
      // Words a button sends go once: ⏎ again waits for the world's answer rather than writing them a second time.
      if ("send" in typing && typing.send) {
        if (sent.current === index) return;
        sent.current = index;
        const button = typing.send;
        return play(typeInto(typing, pace).then(() => pressTarget(button, pace, setHand)));
      }
      return play(typeInto(typing, pace));
    }
    if (step.gesture && "menu" in step.gesture) return play(chooseFromMenu(step.gesture.menu, "menu", pace, setHand));
    if (step.gesture && "pick" in step.gesture) return play(chooseFromMenu(step.gesture.pick, "press", pace, setHand));
    if (step.gesture && "drag" in step.gesture) return dragPane(step.gesture.drag, pace, setHand);
    if (step.gesture && "fieldKey" in step.gesture) return play(pressFieldKey(step.gesture.fieldKey, pace));
    if ((step.gesture && "click" in step.gesture) || pressed) return play(pressTarget(step.target, pace, setHand));
    if (step.command) pressCommand(step.command, pace);
  }, [advance, chapter.world, index, over, pace, play, pressed, scene, step]);

  useEffect(() => {
    if (index >= resume) return undefined;
    const timer = window.setTimeout(perform, REPLAY_MS);
    return () => window.clearTimeout(timer);
  }, [index, perform, resume]);

  // The world as each step began, so going back knows whether the screen is still the one the step before showed.
  const began = useRef<unknown[]>([]);
  useEffect(() => {
    began.current[index] = current.current;
  }, [index]);

  // Back goes to the step before as it began: over a look that left the world as it was, the bubble only moves back;
  // over a step that changed something, or after the learner changed something, the chapter is played again up to it.
  const back = index > 0 && index >= resume;
  const goBack = useCallback(() => {
    const before = index - 1;
    if (!acts(chapter.steps[before]!) && began.current[before] === current.current) setIndex(before);
    else onRewind(before);
  }, [chapter.steps, index, onRewind]);

  // ⏎ performs the step, → moves on from a look and ← goes back over one; every other key reaches the shell
  // untouched, and while a palette the shell opened is up every key is the palette's but the ⏎ held below.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.isTrusted || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || composingKey(event)) return;
      if (ended) {
        if (event.key !== "Enter") return;
        event.preventDefault();
        event.stopPropagation();
        return finish();
      }
      // A composed reply uses the production textarea's Enter handler. An
      // empty field still lets Enter play the guide's next step.
      if (event.key === "Enter" && event.target instanceof HTMLTextAreaElement && event.target.value.trim() && playing.current !== step) return;
      // A step that types into the palette's field keeps ⏎ while the field is empty, to type its words;
      // past them ⏎ is the palette's, which opens the row it highlights.
      const types = field !== null && !fieldFilled(field);
      const open = paletteOpen(useUiStore.getState().overlay);
      // While the coach is still typing into the field, it holds only part of the words: ⏎ there would open the wrong row, so it waits.
      const typing = playing.current && playing.current !== step ? fieldOfStep(playing.current) : null;
      if (open && event.key === "Enter" && typing && !wordsIn(typing, playing.current!)) {
        event.preventDefault();
        event.stopPropagation();
        return;
      }
      if (open && !((types || playing.current === step) && event.key === "Enter")) return;
      if (event.key === "Enter" || (event.key === "ArrowRight" && !acts(step))) {
        event.preventDefault();
        event.stopPropagation();
        perform();
      } else if (event.key === "ArrowLeft" && back && !acts(step)) {
        event.preventDefault();
        event.stopPropagation();
        goBack();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [back, ended, field, finish, goBack, perform, step]);

  const words = (part: string) => say(`practice.${chapter.id}.${step.id}.${part}`);
  // A step that types into a palette says how to type, not the palette's chord, which would close it; past its words, nothing.
  const via: ReactNode = pressed ? say("practice.via.press")
    : field ? (palette && filled ? null : say("practice.via.typeField"))
    : step.command && step.gesture && "click" in step.gesture ? <WithKeys id={step.command} text={say("practice.via.buttonOrKey", { keys: KEYS_MARK })} />
    : step.command ? <WithKeys id={step.command} text={say("practice.via.key", { keys: KEYS_MARK })} />
    : step.gesture && "drag" in step.gesture ? say("practice.via.drag")
    : step.gesture && "type" in step.gesture ? say("practice.via.type")
    : step.gesture && "menu" in step.gesture ? say("practice.via.menu")
    : step.gesture && "pick" in step.gesture ? say("practice.via.pick")
    : step.gesture && "fieldKey" in step.gesture ? <WithKeys label={fieldLabel(step.gesture.fieldKey.key)} text={say("practice.via.fieldKey", { keys: KEYS_MARK })} /> : null;
  const go = last ? say("practice.finish") : step.wait && !over ? say("practice.waiting") : step.wait ? say("practice.next") : acts(step) ? say("practice.try") : say("practice.next");
  // The quest card sits in the lower left; the bubble moves clear of it, then of an open palette or menu.
  const place = besideLayer(clearOf(bubblePlace(ring, step.side, size), rectOf(chapter.quest ? "[data-practice-quest]" : null), size), layerBox, size);
  const title = say(`practice.${chapter.id}.title`);

  return (
    // The guide is not part of the screen it teaches, so a press on its bubble or card is no press on the screen: the
    // keyboard stays in the pane that held it, so a chord the step presses (⌘W, ⌃⇥) acts there, as the learner's own
    // key does afterwards, and a popover or menu the screen has open stays open, as the next step may point into it.
    <div className="pc-layer" data-practice-layer data-keyboard-stays="true" onPointerDown={(event) => event.stopPropagation()} onMouseDown={(event) => event.preventDefault()} data-practice-step={step.id} data-practice-index={index} data-practice-steps={chapter.steps.length} data-practice-ended={ended || undefined} data-practice-settling={settling || undefined} data-practice-waiting={(step.wait && !over && !ended) || undefined} data-practice-scene={(scene && !ended) || undefined}>
      <style>{COACH_CSS}</style>
      {/* What the coach points with, all of it stepping aside while the shell's palette or switcher is up; the chord, marks and hand still sit above the bubble (`z-index` in the style). */}
      {ended ? (chapter.id === FIRST_CHAPTER && next ? <ChoiceCard chapter={chapter} next={next} say={say} onNext={finish} onRestart={onRestart} onHub={onHub} onLeave={onLeave} /> : <EndCard chapter={chapter} next={next} title={title} say={say} onFinish={finish} onRestart={onRestart} onHub={onHub} />) : palette ? null : (
        <>
          {zones.length ? <div className="pc-zdim" /> : null}
          {zones.map((rect, at) => rect ? (
            <div key={ZONES[at]!.key} className={`pc-zone ${ZONES[at]!.key}`} style={{ left: rect.x + 6, top: rect.y + 6, width: rect.w - 12, height: rect.h - 12, animationDelay: `${150 + at * 260}ms` }}>
              <div className="pc-tag">{say(`practice.zone.${ZONES[at]!.key}`)}<small>{say(`practice.zone.${ZONES[at]!.key}Sub`)}</small></div>
            </div>
          ) : null)}
          <div className={`pc-spot${ring && !step.zones && !scene ? "" : " off"}`} style={ring ? { left: ring.x - 3, top: ring.y - 3, width: ring.w + 6, height: ring.h + 6 } : undefined} />
          {flash ? <div className="pc-flash">{keyParts(flash).map((part, at) => <span key={at} className="pc-kc">{part}</span>)}</div> : null}
          {examples.map((at, i) => <span key={i} className="pc-example" style={{ left: at.x, top: at.y }} data-practice-example>{say("practice.example")}</span>)}
          {hand ? <svg className="pc-hand" style={{ left: hand.x - 3, top: hand.y - 2 }} width="24" height="24" viewBox="0 0 18 18" aria-hidden="true"><path d="M1 1l6 15 2.2-6.3L15.5 7.5z" /></svg> : null}
        </>
      )}
      <div className="pc-mode">
        <button type="button" onClick={onHub} data-practice-hub-open>{say("practice.hub")}</button>
        <span>{say("practice.mode", { number: chapter.number, title })}</span>
        <button type="button" className="pc-leave" onClick={onLeave} data-practice-leave>{say("practice.leave")}</button>
      </div>
      {ended || scene ? null : <div ref={bubble} key={step.id} className="pc-bubble" style={{ left: place.x, top: place.y }}>
        {place.arrow ? <div className="pc-arrow" style={place.arrow} /> : null}
        <div className="pc-kick"><span>{words("kick")}</span><span>{say("practice.count", { index: index + 1, total: chapter.steps.length })}</span></div>
        <h3>{words("title")}</h3>
        <p><Emphasis text={palette && step.afterClose ? say("practice.palette.line") : words("text")} /></p>
        {via && !(palette && step.afterClose) ? <div className="pc-via">{via}</div> : null}
        <div className="pc-row">
          {/* Leaving is always where the eye is, a stuck step included; it goes back to the real Hide, and the chapter list keeps where it stopped. */}
          <button type="button" className="pc-exit" onClick={onLeave} data-practice-exit>{say("practice.exit")}</button>
          <div className="pc-dots">{chapter.steps.map((row, at) => <i key={row.id} className={at === index ? "on" : at < index ? "done" : ""} />)}</div>
          {/* While a palette is up every key and press is its own; a press out here would close it. */}
          {back && !palette ? <button type="button" className="pc-back" onClick={goBack} data-practice-back>{say("practice.back")}</button> : null}
          {palette ? null : <button type="button" className="pc-go" onClick={perform} data-practice-go>{go} <span className="pc-kc">⏎</span></button>}
        </div>
      </div>}
      {chapter.quest && !ended && !scene ? <QuestCard chapter={chapter} index={index} title={title} say={say} onRestart={onRestart} /> : null}
    </div>
  );
}

type Placement = { x: number; y: number; arrow: CSSProperties | null };

function bubblePlace(ring: Rect | null, side: PracticeStep["side"], size: { w: number; h: number }): Placement {
  const { w, h } = size;
  const clampX = (x: number) => Math.max(16, Math.min(window.innerWidth - w - 16, x));
  const clampY = (y: number) => Math.max(40, Math.min(window.innerHeight - h - 16, y));
  if (!ring || side === "center") return { x: clampX(window.innerWidth / 2 - w / 2 - 120), y: clampY(window.innerHeight * 0.68), arrow: null };
  const anchor = ring.y + Math.min(ring.h / 2, 140) + (ring.h > 400 ? -60 : 0);
  if (side === "right" || side === "left") {
    const x = clampX(side === "right" ? ring.x + ring.w + 22 : ring.x - w - 22);
    const y = clampY(anchor - h / 2);
    const arrowY = Math.max(20, Math.min(h - 30, anchor - y - 8));
    return { x, y, arrow: side === "right" ? { left: -8, top: arrowY } : { right: -8, top: arrowY, boxShadow: "var(--size-hairline) var(--size-hairline) 0 var(--practice-line)" } };
  }
  if (side === "bottom") {
    const x = clampX(ring.x + ring.w / 2 - w / 2);
    return { x, y: clampY(ring.y + ring.h + 22), arrow: { left: Math.max(16, Math.min(w - 32, ring.x + ring.w / 2 - x - 8)), top: -8 } };
  }
  return { x: clampX(ring.x + 60), y: clampY(ring.y + Math.min(ring.h * 0.3, 260)), arrow: null };
}

/** The bubble lifted above the quest card it would cover, or set beside it when there is no room above; its arrow goes, since it no longer points from where it was. */
function clearOf(place: Placement, card: Rect | null, size: { w: number; h: number }): Placement {
  if (!card) return place;
  const { w, h } = size;
  const covers = place.x < card.x + card.w && place.x + w > card.x && place.y < card.y + card.h && place.y + h > card.y;
  if (!covers) return place;
  const above = card.y - h - 16;
  if (above >= 40) return { x: place.x, y: above, arrow: null };
  return { x: Math.min(window.innerWidth - w - 16, card.x + card.w + 16), y: place.y, arrow: null };
}

/** The bubble moved beside an open palette or menu it would cover, on whichever side has room. */
function besideLayer(place: Placement, palette: Rect | null, size: { w: number; h: number }): Placement {
  if (!palette) return place;
  const { w, h } = size;
  const covers = place.x < palette.x + palette.w && place.x + w > palette.x && place.y < palette.y + palette.h && place.y + h > palette.y;
  if (!covers) return place;
  const left = palette.x - w - 22;
  const x = left >= 16 ? left : Math.min(window.innerWidth - w - 16, palette.x + palette.w + 22);
  return { x, y: Math.max(40, Math.min(window.innerHeight - h - 16, palette.y)), arrow: null };
}

type Say = (key: string, values?: Record<string, unknown>) => string;

/** The chapter's tasks, as its quest card lists them, with the index of each one's step. */
const tasksOf = (chapter: PracticeChapter) => chapter.steps.flatMap((step, at) => (step.quest ? [{ step, at }] : []));

/** A task's chord as keycaps, where this host has one. */
function TaskKeys({ step }: { step: PracticeStep }) {
  return step.command && chordOf(step.command) ? <span className="pc-k"><Keys id={step.command} /></span> : null;
}

type EndProps = { chapter: PracticeChapter; next: PracticeChapter | null; title: string; say: Say; onFinish: () => void; onRestart: () => void; onHub: () => void };

/** The chapter finished: what it taught, from its quest card, and where to go next; ⏎ is the next chapter, or the list after the last. */
function EndCard({ chapter, next, title, say, onFinish, onRestart, onHub }: EndProps) {
  const tasks = chapter.quest ? tasksOf(chapter) : [];
  const toHub = say("practice.toHub");
  const upNext = next ? say("practice.upNext", { number: next.number, title: say(`practice.${next.id}.title`) }) : null;
  const go = next ? say("practice.toChapter", { number: next.number }) : toHub;
  return (
    <>
      <div className="pc-zdim pc-end-dim" />
      <div className="pc-end" data-practice-end>
        <div className="pc-end-head">
          <span className="pc-badge">✓</span>
          <div><div className="pc-kick">{say("practice.ended", { number: chapter.number })}</div><h3>{title}</h3></div>
        </div>
        {tasks.length ? (
          <ul className="pc-learned">
            {tasks.map(({ step }) => <li key={step.id}>{say(`practice.${chapter.id}.${step.id}.quest`)}<TaskKeys step={step} /></li>)}
          </ul>
        ) : null}
        {upNext ? <p className="pc-up">{upNext}</p> : null}
        <div className="pc-row">
          <button type="button" className="pc-back pc-again" onClick={onRestart} data-practice-again>{say("practice.again")}</button>
          {next ? <button type="button" className="pc-go pc-sub" onClick={onHub} data-practice-end-hub>{toHub}</button> : null}
          <button type="button" className="pc-go" onClick={onFinish} data-practice-go>{go} <span className="pc-kc">⏎</span></button>
        </div>
      </div>
    </>
  );
}

type ChoiceProps = { chapter: PracticeChapter; next: PracticeChapter; say: Say; onNext: () => void; onRestart: () => void; onHub: () => void; onLeave: () => void };

/**
 * The first chapter finished: a newcomer has only looked around, so the card asks what next instead of
 * leading on, the three ways drawn alike; ⏎ is still the next chapter, as on every end card.
 */
function ChoiceCard({ chapter, next, say, onNext, onRestart, onHub, onLeave }: ChoiceProps) {
  const ways = [
    { key: "leave", title: say("practice.choice.useNow"), line: say("practice.choice.useNowLine"), press: onLeave, enter: false },
    { key: "next", title: say("practice.choice.keepOn", { number: next.number }), line: say(`practice.${next.id}.title`), press: onNext, enter: true },
    { key: "hub", title: say("practice.choice.pick"), line: say("practice.choice.pickLine"), press: onHub, enter: false },
  ];
  const again = say("practice.hubAgain");
  return (
    <>
      <div className="pc-zdim pc-end-dim" />
      <div className="pc-end" data-practice-end data-practice-choice>
        <div className="pc-end-head">
          <span className="pc-badge">✓</span>
          <div><div className="pc-kick">{say("practice.ended", { number: chapter.number })}</div><h3>{say("practice.choice.choose")}</h3></div>
        </div>
        <div className="pc-ways">
          {ways.map((way) => (
            <button key={way.key} type="button" className="pc-way" onClick={way.press} data-practice-choice-way={way.key} data-practice-go={way.enter || undefined}>
              <span><b>{way.title}</b><small>{way.line}</small></span>
              {way.enter ? <span className="pc-kc">⏎</span> : null}
            </button>
          ))}
        </div>
        <p className="pc-up">{again}</p>
        <div className="pc-row">
          <button type="button" className="pc-back pc-again" onClick={onRestart} data-practice-again>{say("practice.again")}</button>
        </div>
      </div>
    </>
  );
}

function QuestCard({ chapter, index, title, say, onRestart }: { chapter: PracticeChapter; index: number; title: string; say: Say; onRestart: () => void }) {
  const { t } = useInterfaceTranslation();
  const listed = tasksOf(chapter);
  const done = listed.filter((row) => row.at < index).length;
  return (
    <div className="pc-quest" data-practice-quest>
      <div className="pc-qh">
        <small>{t("practice.questHead", { number: chapter.number })}</small>
        <b>{title}</b>
        <div className="pc-bar"><i style={{ width: `${(done / listed.length) * 100}%` }} /></div>
      </div>
      <ol>
        {listed.map(({ step }, row) => (
          <li key={step.id} className={row < done ? "done" : row === done ? "cur" : ""}>
            <span className="pc-ck" />
            {say(`practice.${chapter.id}.${step.id}.quest`)}
            <TaskKeys step={step} />
          </li>
        ))}
      </ol>
      <div className="pc-qf"><span>{done}/{listed.length}</span><button type="button" onClick={onRestart}>{t("practice.questRestart")}</button></div>
    </div>
  );
}
