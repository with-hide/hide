// What's new scene for Hide Bot (beta): a bot takes work on a schedule and
// from the operator. The room of 버그 담당 is open beside Hide and 리뷰 in the
// sidebar's bot tiles, with an earlier post and its 개요 at the right. At
// 09:00 an automation posts 어제 PR 정리해 줘 under its own name, and the bot
// answers it. Then the operator's post, 로그인 오류 고쳐 줘, goes in
// and the bot thinks; it starts a session and a mission, its reply
// naming where they went; 개요 gathers the mission, then its last seven days
// grow; the bot answers that it fixed it and asks to merge, and its tile's dot
// turns to the operator's turn. One thing changes at a time and nothing is
// pressed, since a post is only written. It is drawn from the room's
// own parts and words (`SidebarBots`, `BotFace`, `DeskThreadRowView`,
// `GlancePanel`, `BotWeekLine`), and the bots, posts and work are examples,
// never the operator's.

import { useMemo } from "react";
import type { DeskJob } from "../../desk";
import type { BotWeek } from "../../generated/hided-ws";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot, DeskBotPart, DeskMission, DeskThreadProject, DeskThreadRow } from "../../snapshot";
import { BotWeekLine } from "../desk/bot-week";
import { DeskChatHead } from "../desk/desk-room";
import { botGlance, GlancePanel, sceneProjects } from "../desk/glance-panel";
import { DeskThreadRowView } from "../desk/desk-thread-list";
import { SidebarBots } from "../sidebar-bots";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const HIDE_BOTS_LOOP_MS = 12_500;
/** The automation's 09:00 post goes in, and the bot works on it. */
const AUTOMATED = 600;
/** The bot has answered the automation's post. */
const TIDIED = 1_800;
/** The operator's post goes in, and the bot thinks about it. */
const POSTED = 3_000;
/** It has started a session and a mission: its reply names the project they went to. */
const STARTED = 4_600;
/** 개요 gathers the mission. */
const GATHERED = 5_800;
/** 개요's last seven days count the new work. */
const COUNTED = 6_800;
/** The bot answers that it fixed it and asks to merge; its tile's dot is the operator's turn. */
const ASKS = 8_200;
/** The moment a still picture shows: both posts, the operator's asking, 개요 with the mission and the grown week, the tile's turn dot. */
export const HIDE_BOTS_STILL_MS = 10_000;

const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
/** The scene's clock in the reader's own time, so a still picture says the same times and the automation posts at 09:00. */
const NOW = new Date(2026, 11, 6, 15, 10).getTime();
const NINE = new Date(2026, 11, 6, 9, 0).getTime();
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
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: NOW - 2 * MINUTE, read: true, mission, workers: [], bot: BUGS_ID, thread: 10,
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
  if (at >= STARTED) return "started";
  if (at >= POSTED) return "posted";
  if (at >= TIDIED) return "tidied";
  if (at >= AUTOMATED) return "automated";
  return "room";
}

export function HideBotsScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const asks = at >= ASKS;
  const working = (at >= AUTOMATED && at < TIDIED) || (at >= POSTED && !asks);
  const tiles = [told.hide, told.review, told.bugs].map((one) => ({ bot: one, unread: false, turn: asks && one.id === BUGS_ID, working: working && one.id === BUGS_ID }));
  const glance = useMemo(() => botGlance({ files: [] }, at >= GATHERED ? [told.conductor] : [], BUGS_ID), [at, told]);
  const threads = at >= POSTED ? 3 : at >= AUTOMATED ? 2 : 1;
  const parts: DeskBotPart[] = [{ project: PROJECT, start: false, threads, recent: [] }];
  const titles: Record<number, string> = { 8: told.oldPost, 9: told.autoPost, 10: told.post };
  return (
    <div className={cn("relative flex overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-bots" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {/* The sidebar's bots as one column of tiles, so the room beside it keeps a post's whole bar at the picture's width. */}
      <div className="flex w-(--size-bot-tile) shrink-0 flex-col border-r border-border bg-sidebar pt-sm">
        <SidebarBots tiles={tiles} selected={BUGS_ID} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col" data-scene-room={BUGS_ID}>
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
          <DeskChatHead bot={told.bugs} counts={{ active: working ? 1 : 0, asking: asks ? 1 : 0 }} />
        </div>
        <ol className="flex min-h-0 flex-1 flex-col">
          {postsAt(at, told).map((one) => (
            <li key={one.number} className={one.number === 8 ? undefined : "wns-rise"} data-scene-post={one.number}>
              <DeskThreadRowView row={one} selected={false} jobs={NO_JOBS} bot={told.bugs} places={one.number === 10 && at >= STARTED ? WENT : undefined} onOpen={noop} />
            </li>
          ))}
        </ol>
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
/** Where the new post's sessions went, which its reply bar names at its right end. */
const WENT = { add: false, projects: [PROJECT] };

/**
 * The room's posts at `at`, newest first: the operator's post thought about, at work, then asking; under it the
 * automation's 09:00 post, worked on and answered; under that the earlier one, answered.
 */
function postsAt(at: number, told: Story): DeskThreadRow[] {
  const earlier = row(8, told.oldPost, NOW - DAY - 2 * 60 * MINUTE, { state: "done", mark: "done", mark_read: true, replies: 1, sessions: 1, preview: { kind: "text", text: told.oldReply } });
  const opener = { ...AUTOMATION, name: told.autoName };
  const automated = at < AUTOMATED ? null
    : at < TIDIED ? row(9, told.autoPost, NINE, { opener, state: "working" })
      : row(9, told.autoPost, NINE, { opener, state: "done", mark: "done", replies: 1, sessions: 1, preview: { kind: "text", text: told.autoReply } });
  const post = at < POSTED ? null
    : at < STARTED ? row(10, told.post, NOW, {})
      : at < ASKS ? row(10, told.post, NOW, { state: "working", replies: 1, sessions: 1, preview: { kind: "text", text: told.started } })
        : row(10, told.post, NOW, { state: "asking", mark: "turn", unread: true, replies: 2, sessions: 1, preview: { kind: "text", text: told.ask } });
  return [post, automated, earlier].filter((one): one is DeskThreadRow => one !== null);
}
