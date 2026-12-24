// What's new scene for a Hide Bot thread that runs its own mission (1.4.3): the
// operator asks Hide, in a thread, to fix a screen and its API together; Hide
// answers that it runs this as a mission, and the mission's chip comes into the
// thread's head, its cells filling as its steps finish. The mission asks a
// decision, and its card rises over the thread's box with the recommended
// choice marked; the pointer presses it. The card leaves, the answer stands as
// one line of the conversation where it was given, and the thread goes on by
// itself: Hide says it took the answer, the rest of the steps finish, and the
// mission's end card closes the thread's conversation. Nothing is relayed by
// another session: the thread conducts the mission (with-hide/hide pull request 3945).
// Drawn from the thread's own parts and words (`ThreadHead`, the head's mission
// chip, `DeskChat` with its answer line, `ThreadMissionAsk`, `ThreadMissionEnd`,
// `DeskComposer`); the work is an example, never the operator's, and nothing in
// it is pressed for real.

import { useMemo, useRef } from "react";
import { createActions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { AnswerView } from "../../missionAnswer";
import { missionToneOf, type CellTone } from "../../missions";
import type { DeskItem, DeskJob, Mission } from "../../snapshot";
import { DeskChat } from "../desk/desk-chat";
import { DeskComposer } from "../desk/desk-composer";
import { ThreadHead, ThreadPanelToggle } from "../desk/desk-thread-panel";
import { ThreadMissionAsk, ThreadMissionEnd } from "../desk/thread-mission";
import { MissionChipCard } from "../mission-chip";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const BOT_MISSION_LOOP_MS = 12_000;
/** Hide answers the post: it runs the work as a mission, whose chip comes into the head. */
const STARTED = 900;
/** The mission's first step finishes. */
const FIRST_DONE = 2_000;
/** The mission asks a decision: its card rises over the box, the chip and the panel toggle say it asks. */
const ASKS = 3_000;
/** The pointer comes to the recommended choice and presses it. */
const POINT = 3_900;
const PICK = 4_600;
/** The card leaves; the answer is a line of the conversation, and the thread goes on by itself. */
const ANSWERED = 5_000;
/** Hide says it took the answer, and the next step finishes. */
const RESUMED = 6_200;
const THIRD_DONE = 7_200;
/** Every step is done: the mission's end card closes the conversation. */
const DONE = 8_400;
/** The moment a still picture shows: the answer's line, Hide going on, and the mission's end. */
export const BOT_MISSION_STILL_MS = 10_000;

const THREAD = 12;
const STEPS = 4;
const MISSION_ID = "mission-7";
const MINUTE = 60_000;
/** The scene's clock: the post a few minutes before the reader's now, each line after it a minute apart. */
const POSTED_AGO = 6 * MINUTE;

/** The thread's own presses go nowhere: the scene's parts are drawn, never pressed for real. */
const SCENE_ACTIONS = createActions(() => false);
const noop = () => undefined;
const NO_JOBS: Readonly<Record<string, DeskJob>> = {};

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The thread's post, Hide's lines, the mission and its question, in the reader's language: examples, never the operator's. */
function story(t: Translate, now: number) {
  const posted = now - POSTED_AGO;
  const choices = [t("whatsNewScene.botMission.choice1"), t("whatsNewScene.botMission.choice2")];
  const question = t("whatsNewScene.botMission.question");
  return {
    posted,
    title: t("whatsNewScene.botMission.title"),
    post: t("whatsNewScene.botMission.post"),
    started: t("whatsNewScene.botMission.started"),
    resumed: t("whatsNewScene.botMission.resumed"),
    question,
    choices,
    mission: mission(t("whatsNewScene.botMission.mission"), question, choices, posted),
  };
}
type Story = ReturnType<typeof story>;

/** The mission the thread conducts, as the window holds it while it asks: its decision, the recommended first choice. */
function mission(title: string, decision: string, options: string[], started: number): Mission {
  return {
    id: MISSION_ID, title, workspace_id: "scene", project: "shop", checkout_path: "", device_id: "local", status: "running", scope: "pr", cap: STEPS, repos: [], exempt: false, strength: null,
    conductor: { pane_id: `hide:thread:${THREAD}`, name: `#${THREAD}`, agent_kind: "claude", session: null, present: true, takes_answers: true, thread: { thread: THREAD } },
    nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null,
    decision, question: { key: 1, why: null, options, recommend: 1, node: null, asked_at_unix_ms: started + 3 * MINUTE }, answer: null, answer_failed: null, end_asked: false, conductor_letters: null, safety_net: null, skipped_alone: [], delay_until_unix_ms: null,
    delay: null, report: null, asks: [{ kind: "decision", since_unix_ms: started + 3 * MINUTE }],
    created_at_unix_ms: started, started_at_unix_ms: started, closed_at_unix_ms: null, running: 1, stale: false, github_stale: false, github_read_at_unix_ms: null,
  };
}

/** The decision's choices as the card draws them, open until the press. */
function answerOf(told: Story): AnswerView {
  return { key: 1, options: told.choices, recommend: 1, sent: null, resending: false, closed: false, unreachable: false, reason: null, refused: false };
}

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= DONE) return "done";
  if (at >= RESUMED) return "resumed";
  if (at >= ANSWERED) return "answered";
  if (at >= ASKS) return "asks";
  if (at >= STARTED) return "started";
  return "posted";
}

/** How many of the mission's steps are done by `at`. */
function doneAt(at: number): number {
  if (at >= DONE) return STEPS;
  if (at >= THIRD_DONE) return 3;
  if (at >= RESUMED) return 2;
  if (at >= FIRST_DONE) return 1;
  return 0;
}

/** The chip's cells: the done steps, then the one at work (asking while the decision waits), then those still to come. */
function cellsAt(at: number, asking: boolean): CellTone[] {
  const done = doneAt(at);
  return Array.from({ length: STEPS }, (_, index) => (index < done ? "done" : index === done ? (asking ? "hold" : "working") : "waiting"));
}

/** The conversation by `at`: Hide's answer to the post, the operator's answer to the mission, and Hide going on. */
function itemsAt(at: number, told: Story): DeskItem[] {
  const reply = (id: number, text: string, minutes: number): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: told.posted + minutes * MINUTE, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
  const items: DeskItem[] = [];
  if (at >= STARTED) items.push(reply(2, told.started, 1));
  if (at >= ANSWERED) items.push({ kind: "mission_answer", id: 3, mission: MISSION_ID, question: told.question, answer: told.choices[0]!, option: 1, key: 1, at_ms: told.posted + 4 * MINUTE });
  if (at >= RESUMED) items.push(reply(4, told.resumed, 4));
  return items;
}

export function BotMissionScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t, Date.now()), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const asking = at >= ASKS && at < ANSWERED;
  const done = at >= DONE;
  const thinking = at < STARTED || (at >= ANSWERED && at < RESUMED);
  const items = itemsAt(at, told);
  const point = usePointerAt(scene, at >= POINT && at < ANSWERED ? '[data-thread-mission-option="1"]' : null, { left: 50, top: 70 }, at);
  const chip = at >= STARTED ? (
    <MissionChipCard
      id={MISSION_ID}
      title={told.mission.title}
      status={done ? "done" : "running"}
      done={doneAt(at)}
      total={STEPS}
      cells={cellsAt(at, asking)}
      tone={done ? "done" : missionToneOf("running", asking, false)}
      turn={asking ? "decision" : null}
      delay={null}
      lines={1}
      onOpen={noop}
    />
  ) : null;
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="bot-mission" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{`[data-whats-new-scene="bot-mission"] [data-scene-rise] { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`}</style>
      <ThreadHead
        thread={THREAD}
        title={told.title}
        row={null}
        workspace={null}
        more={null}
        onBack={noop}
        panel={<ThreadPanelToggle open={false} count={at >= STARTED ? 1 : 0} asks={asking} unseen={false} chord={null} onToggle={noop} />}
        chips={chip ? <span key={done ? "done" : "running"} className="wns-pop flex min-w-0" data-scene-chip={`${doneAt(at)}/${STEPS}`}>{chip}</span> : null}
      />
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden" data-scene-items={items.map((item) => item.kind).join(",")}>
        <DeskChat
          items={items}
          first={{ item: 1, text: told.post, mentions: [], attachments: [], at_ms: told.posted, replies: items.length }}
          jobs={NO_JOBS}
          agents={[]}
          working={thinking ? { phase: "thinking", since: told.posted } : null}
          onAsk={async () => false}
          onCopy={async () => false}
          onMention={noop}
          onOpen={noop}
          onAnswer={noop}
          onCancel={noop}
          onRequeue={noop}
          onRetry={noop}
          onMission={noop}
        />
        {done ? (
          <div className="wns-rise px-md pb-sm" data-scene-end="">
            <ThreadMissionEnd mission={{ ...told.mission, status: "done", decision: null, question: null, asks: [] }} ended={{ status: "done", done: STEPS, total: STEPS, waiting: 0 }} onReport={noop} onPull={noop} />
          </div>
        ) : null}
      </div>
      <div className="shrink-0 px-md pb-md">
        {asking ? (
          <div className="wns-rise" data-scene-ask="">
            <ThreadMissionAsk mission={told.mission} thread={THREAD} decision={answerOf(told)} others={[]} device={null} actions={SCENE_ACTIONS} onSend={noop} onOpen={noop} />
          </div>
        ) : null}
        <DeskComposer value="" draft={{ text: "", mentions: [] }} label={t("desk.panel.reply")} placeholder={t("desk.panel.reply")} onChange={noop} onSend={noop} />
      </div>
      <ScenePointer {...point} shown={at >= POINT && at < ANSWERED} pressed={at >= PICK && at < ANSWERED} />
    </div>
  );
}
