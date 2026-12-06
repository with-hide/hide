// What's new scene for Hide Bot (beta): the operator hands work to a bot, and
// the bot also takes work on a schedule, one readable step at a time. The room
// of 버그 담당 is open beside Hide and 리뷰 in the sidebar's bot tiles, an
// earlier post in it and its 개요 at the right. The operator writes 로그인 오류
// 고쳐 줘 in the room's box and sends it; the post's reply is in progress for
// about three seconds, then the bot's reply says it started a session and a
// mission. At 09:00 an automation, 아침
// 정리, posts 어제 PR 정리해 줘 under its own outlined face, and the bot
// answers it. Then 개요 gathers the mission and its last seven days grow, and
// the bot answers that it fixed the login error and asks to merge, its tile's
// dot turning to the operator's turn. Nothing is pressed, since a post is
// only written. The working line's owl is left out of the reply bar (another
// change removes it there); its words stay. So a reply reads whole at the
// picture's width, the bar names no project (개요 does) and the box shows its
// agent bar without the permission menu. Drawn from the room's own parts
// and words (`SidebarBots`, `DeskChatHead`, `DeskThreadRowView`,
// `DeskComposer`, `GlancePanel`, `BotWeekLine`); the bots, posts and work are
// examples, never the operator's.

import { useMemo } from "react";
import type { DeskJob } from "../../desk";
import type { BotWeek } from "../../generated/hided-ws";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskAgent, DeskBot, DeskBotPart, DeskMission, DeskThreadProject, DeskThreadRow } from "../../snapshot";
import { BotWeekLine } from "../desk/bot-week";
import { DeskChatHead } from "../desk/desk-room";
import { botGlance, GlancePanel, sceneProjects } from "../desk/glance-panel";
import { DeskAgentBar, DeskComposer } from "../desk/desk-composer";
import { DeskThreadRowView } from "../desk/desk-thread-list";
import { SidebarBots } from "../sidebar-bots";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const HIDE_BOTS_LOOP_MS = 13_500;
/** The operator's words come into the box a letter at a time, then are sent: the post goes in, its reply in progress. */
const TYPE = 400;
const TYPED = 1_500;
const SENT = 1_800;
/** About three seconds on, the bot's reply says it started a session and a mission. */
const STARTED = 4_800;
/** The automation's 09:00 post goes in, and the bot works on it. */
const AUTOMATED = 6_000;
/** The bot has answered the automation's post. */
const TIDIED = 7_200;
/** 개요 gathers the mission. */
const GATHERED = 8_400;
/** 개요's last seven days count the new work. */
const COUNTED = 9_200;
/** The bot answers that it fixed it and asks to merge; its tile's dot is the operator's turn. */
const ASKS = 10_200;
/** The moment a still picture shows: both posts, the operator's asking, 개요 with the mission and the grown week, the tile's turn dot. */
export const HIDE_BOTS_STILL_MS = 11_500;

const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
/** The scene's clock in the reader's own time, so a still picture says the same times: the operator posts at 08:50 and the automation at 09:00. */
const NOW = new Date(2026, 11, 6, 8, 50).getTime();
const NINE = new Date(2026, 11, 6, 9, 0).getTime();
/** The one agent the room's box offers, as the box's agent bar names it. */
const AGENTS: DeskAgent[] = [{ id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus 5.5" }], efforts: [{ id: "high", label: "high" }] }];
/** The reply bar's working line keeps its words and leaves out its owl, which another change takes off the bar. */
const NO_OWL = `[data-whats-new-scene="hide-bots"] [data-working-owl] { display: none; }`;
const AUTOMATION = { kind: "automation" as const, id: "tidy-prs", day: "2026-12-06" };
const BUGS_ID = "bugs";
const MISSION_ID = "mission-201";
const PROJECT: DeskThreadProject = { id: "shop-app", label: "shop-app", gone: false };

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, ...part };
}

function row(number: number, text: string, at: number, part: Partial<DeskThreadRow>): DeskThreadRow {
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: part.preview ? at + MINUTE : undefined, agent: "claude", title: text, text, text_cut: false,
    files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "thinking", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1, bot: BUGS_ID, ...part,
  };
}

/** The bot's week as the core counts it: `threads`, `sessions` and `missions` of the seven days, the last day's share `today`. */
function week(micro: number, tokens: number, threads: number, sessions: number, missions: number, today: number): BotWeek {
  const days = [0.3, 0, 0.5, 0.2, 0, 0.4, today].map((share, at) => ({ date: new Date(NOW - (6 - at) * DAY).toISOString().slice(0, 10), micro_usd: Math.round(share * 1_000_000) }));
  return {
    bot: BUGS_ID, micro_usd: micro, tokens, days, models: [], models_more: 0, projects: [], projects_more: 0, costly: [],
    threads, replies: threads, sessions, worked_ms: sessions * 9 * MINUTE, missions, missions_ended: 0, unpriced_agents: [], partial: false, waiting: false, stale: false, limited: false,
  };
}
const WEEK_BEFORE = week(1_900_000, 340_000, 2, 2, 0, 0.2);
const WEEK_AFTER = week(5_400_000, 1_020_000, 3, 4, 1, 1);

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bots, posts and work, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const bugs = bot(BUGS_ID, t("whatsNewScene.hideBots.bugs"), { look: { animal: "penguin", color: "teal" }, look_picked: true });
  const mission: DeskMission = { id: MISSION_ID, title: t("whatsNewScene.hideBots.mission"), status: "running", done: 1, total: 3, turn: null, delay: null };
  const conductor: DeskJob = {
    id: "pane:c1", agent_id: null, pane_id: "c1", title: t("whatsNewScene.hideBots.mission"), agent_kind: "claude", project: { workspace_id: PROJECT.id, label: PROJECT.label }, location: { kind: "checkout", label: "main" },
    state: "open", activity: "working", queue_position: null, now: t("whatsNewScene.hideBots.conductorNow"), plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: NOW - 2 * MINUTE, read: true, mission, workers: [], bot: BUGS_ID, thread: 9,
  };
  return {
    hide: bot("hide", "Hide", { default: true }),
    review: bot("review", t("whatsNewScene.hideBots.review"), { look: { animal: "otter", color: "coral" }, look_picked: true }),
    bugs, conductor,
    oldPost: t("whatsNewScene.hideBots.oldPost"), oldReply: t("whatsNewScene.hideBots.oldReply"),
    autoName: t("whatsNewScene.hideBots.autoName"), autoPost: t("whatsNewScene.hideBots.autoPost"), autoReply: t("whatsNewScene.hideBots.autoReply"),
    post: t("whatsNewScene.hideBots.post"), started: t("whatsNewScene.hideBots.started"), ask: t("whatsNewScene.hideBots.ask"),
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= ASKS) return "asks";
  if (at >= COUNTED) return "counted";
  if (at >= GATHERED) return "gathered";
  if (at >= TIDIED) return "tidied";
  if (at >= AUTOMATED) return "automated";
  if (at >= STARTED) return "started";
  if (at >= SENT) return "posted";
  if (at >= TYPE) return "typing";
  return "room";
}

export function HideBotsScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const asks = at >= ASKS;
  const working = at >= SENT && !asks;
  const active = (at >= SENT && !asks ? 1 : 0) + (at >= AUTOMATED && at < TIDIED ? 1 : 0);
  const tiles = [told.hide, told.review, told.bugs].map((one) => ({ bot: one, unread: false, turn: asks && one.id === BUGS_ID, working: working && one.id === BUGS_ID }));
  const glance = useMemo(() => botGlance({ files: [] }, at >= GATHERED ? [told.conductor] : [], BUGS_ID), [at, told]);
  const threads = at >= AUTOMATED ? 3 : at >= SENT ? 2 : 1;
  const parts: DeskBotPart[] = [{ project: PROJECT, start: false, threads, recent: [] }];
  const titles: Record<number, string> = { 8: told.oldPost, 9: told.post, 10: told.autoPost };
  return (
    <div className={cn("relative flex overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-bots" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{NO_OWL}</style>
      {/* The sidebar's bots as one column of tiles, so the room beside it keeps a post's whole bar at the picture's width. */}
      <div className="flex w-(--size-bot-tile) shrink-0 flex-col border-r border-border bg-sidebar pt-sm">
        <SidebarBots tiles={tiles} selected={BUGS_ID} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col" data-scene-room={BUGS_ID}>
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
          <DeskChatHead bot={told.bugs} counts={{ active, asking: asks ? 1 : 0 }} />
        </div>
        <ol className="flex min-h-0 flex-1 flex-col overflow-hidden">
          {postsAt(at, told).map((one) => (
            <li key={one.number} className={one.number === 8 ? undefined : "wns-rise"} data-scene-post={one.number}>
              <DeskThreadRowView row={one} selected={false} jobs={NO_JOBS} bot={told.bugs} onOpen={noop} />
            </li>
          ))}
        </ol>
        <div className="shrink-0 px-md pb-md" data-scene-box={typed(told.post, at) === "" ? "empty" : "typing"}>
          <DeskComposer value={typed(told.post, at)} draft={{ text: typed(told.post, at), mentions: [] }} label={t("desk.composer.labelOf", { name: told.bugs.name })} placeholder={t("desk.composer.placeholderOf", { name: told.bugs.name })} onChange={noop} onSend={noop}>
            <DeskAgentBar agents={AGENTS} selection={SELECTION} onAgent={noop} onModel={noop} onEffort={noop} />
          </DeskComposer>
        </div>
      </div>
      <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-glance={glance.missions.length} data-scene-week={at >= COUNTED ? "grown" : "before"}>
        <GlancePanel
          glance={glance}
          week={<BotWeekLine read={{ state: "ready", week: at >= COUNTED ? WEEK_AFTER : WEEK_BEFORE, failed: false }} onOpen={noop} />}
          projects={sceneProjects(glance, parts)}
          automations={null}
          threadLabel={(thread) => `#${thread} ${titles[thread] ?? ""}`}
          onMission={noop}
          onFile={noop}
          onFold={noop}
        />
      </div>
    </div>
  );
}

const noop = () => undefined;
const NO_JOBS: Readonly<Record<string, DeskJob>> = {};

/** The operator's words as typed by `at`, a whole letter at a time; empty before typing and once sent. */
function typed(words: string, at: number): string {
  if (at < TYPE || at >= SENT) return "";
  const letters = Array.from(words);
  return letters.slice(0, Math.round(letters.length * Math.min(1, (at - TYPE) / (TYPED - TYPE)))).join("");
}

/**
 * The room's posts at `at`, newest first: the automation's 09:00 post, worked on and answered; under it the
 * operator's post, in progress, at work, then asking; under that the earlier one, answered.
 */
function postsAt(at: number, told: Story): DeskThreadRow[] {
  const earlier = row(8, told.oldPost, NOW - DAY - 2 * 60 * MINUTE, { state: "done", mark: "done", mark_read: true, replies: 1, sessions: 1, preview: { kind: "text", text: told.oldReply } });
  const opener = { ...AUTOMATION, name: told.autoName };
  const automated = at < AUTOMATED ? null
    : at < TIDIED ? row(10, told.autoPost, NINE, { opener })
      : row(10, told.autoPost, NINE, { opener, state: "done", mark: "done", replies: 1, sessions: 1, preview: { kind: "text", text: told.autoReply } });
  const post = at < SENT ? null
    : at < STARTED ? row(9, told.post, NOW, {})
      : at < ASKS ? row(9, told.post, NOW, { state: "working", replies: 1, sessions: 1, preview: { kind: "text", text: told.started } })
        : row(9, told.post, NOW, { state: "asking", mark: "turn", unread: true, replies: 2, sessions: 1, preview: { kind: "text", text: told.ask } });
  return [automated, post, earlier].filter((one): one is DeskThreadRow => one !== null);
}
