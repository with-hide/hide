// What's new scene for bot automations (1.5.1, the practice's automation chapter): Hide, the default bot, takes everyday
// jobs said in words and does them on its own later. Late in the evening the operator asks Hide to tell them once the
// Jeju flight drops below 100,000 won; Hide answers in one line and the automation's card stands under its answer
// (every hour, until it drops below 100,000 won). Then they ask to be called tomorrow at nine to send the tax papers, and
// the call's card stands under the next answer. The night passes quietly: the conversation dims, the scene's small clock
// runs from 23:10 to 09:00, and today's day line comes in. At nine the call rings over the box with its own buttons, and
// Hide tells the fare found, the automation's thread at the head of its words. The room stands with its panel
// folded, so the conversation takes the picture's width. Drawn from the room's own parts and words (`DeskChatHead`,
// `SceneTalk`, `ReplyAutomationCards`, `useChecksTray`) and the core's shapes, as the practice's automation world stages them (`practice/worlds/automation.ts`); the clock is the
// scene's own, standing for the night passing. The fares and papers are examples, never the operator's.

import { MoonIcon, SunIcon } from "lucide-react";
import { useMemo } from "react";
import { newestCards, replyCards, threadAuto } from "../../autoCard";
import type { DeskItem, ThreadTurnLine } from "../../desk";
import { nowParts } from "../../deskNow";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { Automation, AutomationSchedule, DeskBot, DeskCheck, DeskThreadAsk, DeskThreadRow } from "../../snapshot";
import { ReplyAutomationCards } from "../desk/auto-card";
import { useChecksTray, type CheckPresses } from "../desk/checks-tray";
import { DeskChatHead } from "../desk/desk-room";
import type { AutomationPresses } from "../desk/glance-automations";
import { ThreadAutos, type ThreadAutoReads } from "../desk/thread-face";
import { sceneAnswer, sceneSaid, SceneTalk, sceneThread } from "./bot-talk";
import { SCENE_CSS, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const BOT_AUTOMATION_LOOP_MS = 12_000;
/** The operator asks for the fare's watch; Hide thinks, then answers with the automation's card under its words. */
const WAIT_ASKED = 300;
const WAIT_MADE = 1_500;
/** The operator asks to be called tomorrow at nine; Hide answers with the call's card. */
const CALL_ASKED = 3_400;
const CALL_MADE = 4_600;
/** The night: the conversation dims and the clock runs from 23:10 to 09:00. */
const NIGHT = 6_600;
/** Nine o'clock: the call rings at the conversation's foot. */
const MORNING = 8_000;
/** Hide tells the fare found, its thread's line under its words. */
const FOUND = 9_000;
/** The moment a still picture shows: both automations made, the call ringing, the fare found. */
export const BOT_AUTOMATION_STILL_MS = 10_600;

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const BOT_ID = "hide";
/** Hide's lasting conversation and the two automations' threads, numbered as the core numbers them. */
const TALK = 1;
const THREAD = { fare: 14, call: 15 } as const;
const AUTOMATION = { fare: "jeju-under-100k", call: "tax-papers" } as const;
/** The conversation's items in the order they come. */
const ITEM = { waitAsk: 1, waitMade: 2, callAsk: 3, callMade: 4, found: 5 } as const;
/** The call's own question in its thread. */
const CALL_ITEM = 2;
/** The fare is looked at every hour, until a run finds it under 100,000 won. */
const HOURLY: AutomationSchedule = { kind: "every_hours", hours: 1, time: "00:00" };
/** The evening the asks are made at, in minutes of the day, and the night from it to nine. */
const EVENING_MINUTES = 23 * 60 + 10;
const NIGHT_MINUTES = 24 * 60 + 9 * 60 - EVENING_MINUTES;

const WORDS = ["waitAsk", "waitMade", "waitName", "waitTask", "waitUntil", "callAsk", "callMade", "callName", "callTask", "callRing", "callDone", "callAgain", "found", "foundNote"] as const;
type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/**
 * The scene's Hide, words and times in the reader's language and on the reader's clock: the asks at 23:10 last night and
 * the call and the fare at nine this morning, so the cards, the call's head and the 자동화 tab read the next hour, 00:00,
 * and today's 09:00, as the room would. A thread's line says how long ago on the reader's clock, so it reads its reply as now.
 */
function story(t: Translate) {
  const nine = new Date();
  nine.setHours(9, 0, 0, 0);
  const morning = nine.getTime();
  const evening = morning - 24 * HOUR + (EVENING_MINUTES - 9 * 60) * MINUTE;
  const pad = (value: number) => String(value).padStart(2, "0");
  const hide: DeskBot = {
    id: BOT_ID, name: "Hide", default: true, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6,
  };
  const words = Object.fromEntries(WORDS.map((key) => [key, t(`whatsNewScene.botAutomation.${key}`)])) as Record<(typeof WORDS)[number], string>;
  return { hide, morning, evening, date: `${nine.getFullYear()}-${pad(nine.getMonth() + 1)}-${pad(nine.getDate())}`, words, now: Date.now() };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` is in, as the scene names it. */
function beatOf(at: number): string {
  if (at >= FOUND) return "found";
  if (at >= MORNING) return "ringing";
  if (at >= NIGHT) return "night";
  if (at >= CALL_MADE) return "call-made";
  if (at >= CALL_ASKED) return "call-asked";
  if (at >= WAIT_MADE) return "wait-made";
  if (at >= WAIT_ASKED) return "wait-asked";
  return "evening";
}

export function BotAutomationScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const automations = useMemo(() => automationsAt(at, told), [at, told]);
  const talk = useMemo(() => talkAt(at, told), [at, told]);
  // A thread's line reads the bolt of the automation that wakes it from the scene's automations, not the window's.
  const reads = useMemo<ThreadAutoReads>(() => ({ useAuto: (thread) => (thread === undefined ? null : threadAuto(thread, automations)), useZone: () => undefined }), [automations]);
  const newest = useMemo(() => newestCards(talk.items, automations, TALK), [talk.items, automations]);
  const held = useMemo(() => (item: number) => {
    const reply = talk.items.find((one) => one.id === item);
    if (reply?.kind !== "reply") return null;
    return <ReplyAutomationCards cards={replyCards(reply, automations, TALK, newest)} zone={undefined} presses={NO_PRESSES} onRegister={null} onEditDraft={null} />;
  }, [talk.items, automations, newest]);
  const checks = useMemo<DeskCheck[]>(() => automations.flatMap(({ name, thread }) => (thread?.ask ? [{
    id: `desk:${thread.number}:${thread.ask.item}`, thread: thread.number, title: name, since_unix_ms: thread.ask.at_ms, automation: true, folds: true,
    what: { kind: "question", question: thread.ask.question, choices: thread.ask.choices ?? [], writes: false },
  } satisfies DeskCheck] : [])), [automations]);
  const tray = useChecksTray({ checks, conversation: TALK, folded: false, onToggle: noop, answering: null, agents: [], presses: NO_CHECK_PRESSES });
  const night = at >= NIGHT && at < MORNING;
  return (
    <div className="relative flex aspect-[2/1] flex-col overflow-hidden bg-background text-foreground" data-whats-new-scene="bot-automation" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      {/* The room with its panel folded, so the conversation, its cards and the call at its foot take the picture's width. */}
      <div className="relative flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
        <DeskChatHead bot={told.hide} now={nowParts({ asking: checks.length, reads: 0, active: talk.working ? 1 : 0 })} onUnfold={noop} />
        <SceneClock at={at} />
      </div>
      <ThreadAutos.Provider value={reads}>
        {/* Held to the bottom as the room is: a new message comes in under the others, and those past the top move out of view. */}
        <div className={cn("flex min-h-0 flex-1 flex-col justify-end overflow-hidden transition-opacity duration-500", night && "opacity-(--opacity-dimmed)")} data-scene-room={BOT_ID} data-scene-threads={talk.threads.map((one) => one.number).join(",")} data-scene-automations={automations.map((one) => one.id).join(",")}>
          <SceneTalk bot={told.hide} items={talk.items} threads={talk.threads} asks={talk.asks} working={talk.working} held={held} days />
          {tray === null ? null : <div className="mx-auto w-full max-w-(--size-editor-measure) shrink-0 px-lg pb-sm"><div className="overflow-hidden rounded-lg border border-warning/50" data-scene-checks={checks.length}>{tray}</div></div>}
        </div>
      </ThreadAutos.Provider>
    </div>
  );
}

const noop = () => undefined;
const NO_PRESSES: AutomationPresses = { onAction: noop, onChange: noop, onEditTask: noop, onCompose: noop };
const taken = () => Promise.resolve({ ok: true } as const);
const NO_CHECK_PRESSES: CheckPresses = { onAnswer: taken, onWrite: noop, onOpen: noop, onMission: noop, onRetry: taken, onContinue: taken, onResume: noop, onMore: taken };
/** A message, a card and a thread's line rise in as they come; the call pops in. */
const ROOM_CSS = `[data-whats-new-scene="bot-automation"] :is([data-scroll-anchor], [data-desk-line], [data-auto-reply-cards]) { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }
[data-whats-new-scene="bot-automation"] [data-scene-checks] { animation: wns-pop 0.45s cubic-bezier(0.3, 1.6, 0.5, 1) both; }
@media (prefers-reduced-motion: reduce) { [data-whats-new-scene="bot-automation"] :is([data-scroll-anchor], [data-desk-line], [data-auto-reply-cards], [data-scene-checks]) { animation: none; } }`;

/** The scene's clock at `at`: 23:10 through the evening, then running through the night to 09:00, the moon turning to the sun. */
function SceneClock({ at }: { at: number }) {
  const ran = Math.min(1, Math.max(0, (at - NIGHT) / (MORNING - NIGHT)));
  const minutes = (EVENING_MINUTES + Math.round(ran * NIGHT_MINUTES)) % (24 * 60);
  const digits = `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
  const morning = at >= MORNING;
  const Mark = morning ? SunIcon : MoonIcon;
  return (
    <span className={cn("pointer-events-none absolute top-1/2 left-1/2 flex -translate-y-1/2 -translate-x-1/2 items-center gap-xs rounded-full border border-border bg-background px-sm py-xxs text-caption tabular-nums shadow-raised", morning ? "text-foreground" : "text-muted-foreground")} data-scene-clock={digits}>
      <Mark aria-hidden="true" className={cn("size-(--size-icon-sm)", morning && "text-warning")} />
      {digits}
    </span>
  );
}

/**
 * The conversation at `at`: the fare's ask and Hide's answer, the call's ask and its answer, each thought about first;
 * then at nine the call's thread asking under the answer that made it, and Hide's words telling the fare found, the fare's
 * thread's line under them as under the answer that made it.
 */
function talkAt(at: number, told: Story): { items: DeskItem[]; threads: DeskThreadRow[]; asks: DeskThreadAsk[]; working: ThreadTurnLine | null } {
  const { words, evening, morning } = told;
  const items: DeskItem[] = [];
  const threads: DeskThreadRow[] = [];
  const asks: DeskThreadAsk[] = [];
  if (at >= WAIT_ASKED) items.push(sceneSaid(ITEM.waitAsk, words.waitAsk, evening));
  if (at >= WAIT_MADE) items.push(sceneAnswer(ITEM.waitMade, "claude", words.waitMade, evening + MINUTE / 6));
  if (at >= CALL_ASKED) items.push(sceneSaid(ITEM.callAsk, words.callAsk, evening + MINUTE));
  if (at >= CALL_MADE) items.push(sceneAnswer(ITEM.callMade, "claude", words.callMade, evening + MINUTE + MINUTE / 6));
  if (at >= MORNING) {
    const opener = { kind: "automation" as const, id: AUTOMATION.call, name: words.callName, day: "" };
    threads.push(sceneThread(THREAD.call, BOT_ID, words.callName, morning, ITEM.callMade, { opener, state: "asking", mark: "turn", last_reply_at_unix_ms: told.now }));
    asks.push({ id: `desk:${THREAD.call}:${CALL_ITEM}`, thread: THREAD.call, bot: BOT_ID, title: words.callName, since_unix_ms: told.now, ask: { kind: "question", line: words.callRing }, menu: { replies: 0, unread: false, running: 0 } });
  }
  if (at >= FOUND) {
    items.push(sceneAnswer(ITEM.found, "claude", words.found, morning + MINUTE, { automation_threads: [THREAD.fare] }));
    const opener = { kind: "automation" as const, id: AUTOMATION.fare, name: words.waitName, day: "" };
    threads.push(sceneThread(THREAD.fare, BOT_ID, words.waitName, morning, ITEM.waitMade, { opener, mark: "done", unread: true, preview: { kind: "text", text: words.foundNote }, last_reply_at_unix_ms: told.now }));
  }
  const thinking = (at >= WAIT_ASKED && at < WAIT_MADE) || (at >= CALL_ASKED && at < CALL_MADE);
  return { items, threads, asks, working: thinking ? { phase: "thinking", since: null } : null };
}

/** A Hide automation as the core's `automations` section lists it. */
function automation(id: string, name: string, task: string, schedule: AutomationSchedule, part: Partial<Automation>): Automation {
  return { id, name, task, schedule, reads_as: schedule, next_run_at_unix_ms: null, agent: { kind: "claude" }, bot: { id: BOT_ID }, running: false, done: false, unseen: 0, records: [], notify: "found", ...part };
}

/**
 * The automations at `at`, each made outright under the answer that says so: the fare's hourly look, next at midnight
 * until nine, when its run finds the fare under 100,000 won; and the call, due at nine, which then rings with its two answers.
 */
function automationsAt(at: number, told: Story): Automation[] {
  const { words, evening, morning, date } = told;
  const list: Automation[] = [];
  if (at >= WAIT_MADE) {
    const found = at >= FOUND;
    list.push(automation(AUTOMATION.fare, words.waitName, words.waitTask, HOURLY, {
      origin: { thread: TALK, item: ITEM.waitMade }, until: { done: words.waitUntil },
      next_run_at_unix_ms: found ? morning + HOUR : evening + 50 * MINUTE,
      ...(found ? { thread: { number: THREAD.fare, bot: BOT_ID, state: "done" as const }, outcomes: { last: { at_unix_ms: morning, outcome: "found" as const, note: words.foundNote }, found_at_unix_ms: morning } } : {}),
    }));
  }
  if (at >= CALL_MADE) {
    const ringing = at >= MORNING;
    list.push(automation(AUTOMATION.call, words.callName, words.callTask, { kind: "once", date, time: "09:00" }, {
      notify: "call", origin: { thread: TALK, item: ITEM.callMade }, next_run_at_unix_ms: ringing ? null : morning,
      ...(ringing ? { thread: { number: THREAD.call, bot: BOT_ID, state: "asking" as const, ask: { item: CALL_ITEM, question: words.callRing, choices: [words.callDone, words.callAgain], at_ms: morning, call: true } } } : {}),
    }));
  }
  return list;
}
