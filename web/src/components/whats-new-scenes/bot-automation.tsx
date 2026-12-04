// What's new scene for bot automations (PRD bot-automation D-27, B22): an
// automation writes its post in a bot's room at its time. The room of 아침
// 정리 holds an older post of the operator's, and its 개요 lists the
// automation under 자동화 1 with its schedule and next time. At nine its post
// rises at the top of the room, named by the automation with its repeat
// face, never as the operator's; the bot thinks, answers with its one line,
// and finishes, and the automation's row in 개요 names that thread as its
// last. It is drawn from the room's own parts and words (`BotFace`,
// `DeskThreadRowView`, `GlancePanel`, `GlanceAutomations`), and the bot, the
// automation and the posts are examples, never the operator's.

import { useMemo } from "react";
import type { DeskJob } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/translator";
import type { Automation, AutomationRecord, DeskBot, DeskThreadRow } from "../../snapshot";
import { BotFace } from "../bot-mark";
import { GlanceAutomations } from "../desk/glance-automations";
import { botGlance, GlancePanel, sceneProjects } from "../desk/glance-panel";
import { DeskThreadRowView } from "../desk/desk-thread-list";
import { SCENE_CSS, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const BOT_AUTOMATION_LOOP_MS = 9_000;
/** The automation's time comes: its post rises at the top of the room and is thought about. */
const POSTED = 1_500;
/** The bot answers with its one line. */
const ANSWERED = 3_600;
/** The post is done, and 개요's automation names it as its last thread. */
const DONE = 5_400;
/** The moment a still picture shows: the post done, 개요's row naming it. */
export const BOT_AUTOMATION_STILL_MS = 7_000;

const MINUTE = 60_000;
const BOT_ID = "morning";
const AUTOMATION_ID = "triage";
const THREAD = 57;

function row(number: number, part: Partial<DeskThreadRow>, at: number): DeskThreadRow {
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, agent: "claude", title: "", text: "", text_cut: false,
    files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "done", wait: null, unread: false, mark: "done", mark_read: true, blocked: null, rev: 1, bot: BOT_ID, ...part,
  };
}

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bot, automation and posts in the reader's language, at nine this morning and tomorrow's nine on the reader's clock. */
function story(t: Translate) {
  const nine = new Date();
  nine.setHours(9, 0, 0, 0);
  const today = nine.getTime();
  const bot: DeskBot = {
    id: BOT_ID, name: t("whatsNewScene.botAutomation.bot"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const name = t("whatsNewScene.botAutomation.automation");
  const day = `${String(nine.getMonth() + 1).padStart(2, "0")}-${String(nine.getDate()).padStart(2, "0")}`;
  const task = t("whatsNewScene.botAutomation.task");
  return {
    bot, name, today,
    earlier: row(52, { title: t("whatsNewScene.botAutomation.earlier"), text: t("whatsNewScene.botAutomation.earlier"), replies: 1, preview: { kind: "text", text: t("whatsNewScene.botAutomation.earlierReply") } }, today - 26 * 60 * MINUTE),
    post: (part: Partial<DeskThreadRow>) => row(THREAD, { opener: { kind: "automation", id: AUTOMATION_ID, name, day }, title: `${name} · ${day}`, text: task, unread: true, mark_read: false, ...part }, today),
    reply: t("whatsNewScene.botAutomation.reply"),
  };
}
type Story = ReturnType<typeof story>;

export function BotAutomationScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const posts = useMemo(() => postsAt(at, told), [at, told]);
  const automations = useMemo(() => [automationAt(at, told)], [at, told]);
  const glance = useMemo(() => botGlance({ sessions: [], files: [], files_more: 0 }, [], BOT_ID), []);
  return (
    <div className="relative flex aspect-[2/1] overflow-hidden bg-background text-foreground" data-whats-new-scene="bot-automation" data-scene-beat={at >= DONE ? "done" : at >= ANSWERED ? "answered" : at >= POSTED ? "posted" : "waiting"} aria-hidden>
      <style>{SCENE_CSS}</style>
      <div className="flex min-w-0 flex-1 flex-col" data-scene-room={BOT_ID}>
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
          <BotFace bot={told.bot} size="row" />
          <span className="text-body font-semibold">{told.bot.name}</span>
        </div>
        <ol className="flex min-h-0 flex-1 flex-col">
          {posts.map((one) => (
            <li key={one.number} className={one.number === THREAD ? "wns-rise" : undefined}>
              <DeskThreadRowView row={one} selected={false} jobs={NO_JOBS} bot={told.bot} onOpen={noop} />
            </li>
          ))}
        </ol>
      </div>
      <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-glance-automations={automations.length}>
        <GlancePanel glance={glance} projects={sceneProjects(glance, BOT_ID)} automations={<GlanceAutomations automations={automations} desk={null} onOpen={noop} onNew={noop} />} threadLabel={(thread) => `#${thread}`} onThread={noop} onMission={noop} onSession={noop} onFile={noop} onFold={noop} />
      </div>
    </div>
  );
}

const noop = () => undefined;
const NO_JOBS: Readonly<Record<string, DeskJob>> = {};

/** The room's posts at `at`: the operator's older one, and from nine the automation's on top, thought about, answered, done. */
function postsAt(at: number, told: Story): DeskThreadRow[] {
  const post = at < POSTED ? null
    : at < ANSWERED ? told.post({ state: "thinking", mark: "going" })
      : at < DONE ? told.post({ state: "working", mark: "going", replies: 1, preview: { kind: "text", text: told.reply } })
        : told.post({ replies: 1, preview: { kind: "text", text: told.reply } });
  return [post, told.earlier].filter((one): one is DeskThreadRow => one !== null);
}

/** The automation as 개요 lists it at `at`: due at nine, running while its post is answered, then due tomorrow with the post as its last. */
function automationAt(at: number, told: Story): Automation {
  const running = at >= POSTED && at < DONE;
  const run: AutomationRecord = { kind: "run", number: 12, trigger: "scheduled", started_at_unix_ms: told.today, state: at >= DONE ? "succeeded" : "running", attempt: 1, seen: false, opened: false, resumable: false, conversation_missing: false, thread: { number: THREAD, bot: BOT_ID, state: at >= DONE ? "done" : "working" } };
  const before: AutomationRecord = { kind: "run", number: 11, trigger: "scheduled", started_at_unix_ms: told.today - 24 * 60 * MINUTE, ended_at_unix_ms: told.today - 24 * 60 * MINUTE + 4 * MINUTE, state: "succeeded", attempt: 1, seen: true, opened: false, resumable: false, conversation_missing: false, thread: { number: 49, bot: BOT_ID, state: "done" } };
  return {
    id: AUTOMATION_ID, name: told.name, task: "", schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" },
    next_run_at_unix_ms: at < POSTED ? told.today : running ? null : told.today + 24 * 60 * MINUTE, agent: { kind: "claude" }, bot: { id: BOT_ID },
    running, done: false, unseen: 0, records: at >= POSTED ? [run, before] : [before],
  };
}
