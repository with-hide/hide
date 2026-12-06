// What's new scene for Hide Bot (beta): a bot is for any work, here an
// investing bot, and it takes work from the operator and on a schedule, one
// readable step at a time. The room of 투자 is open beside Hide and 마케팅 in
// the sidebar's bot tiles, an earlier post in it and its 개요 at the right; the
// room reads like a chat, oldest first, each new post coming in at the bottom
// and the ones above moving up.
// The operator writes 이번 주 관심 종목 뉴스 정리해 줘 in the room's box and
// sends it; the post's reply is in progress for about three seconds, then the
// bot's reply says it started a session, and 개요 gathers the report file it
// writes. At 08:30 an automation, 아침 시장 브리핑, posts 어제 시장 요약해 줘
// under its own outlined face, and the bot answers it. Then the bot says the
// report is done and asks the operator to look, its tile's dot turning to the
// operator's turn. Nothing is pressed, since a post is only written. The
// working line's owl is left out of the reply bar (another change removes it
// there); its words stay, and the box shows its agent bar without the
// permission menu, so the words read whole at the picture's width. Drawn from
// the room's own parts and words (`SidebarBots`, `DeskChatHead`,
// `DeskThreadList`, `DeskComposer`, `GlancePanel`, `BotWeekLine`); the
// bots, posts and work are examples with no real prices or names of stocks,
// never the operator's.

import { useMemo } from "react";
import type { DeskJob } from "../../desk";
import type { BotWeek } from "../../generated/hided-ws";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskAgent, DeskBot, DeskBotPart, DeskGlanceFile, DeskThreadProject, DeskThreadRow } from "../../snapshot";
import { BotWeekLine } from "../desk/bot-week";
import { DeskAgentBar, DeskComposer } from "../desk/desk-composer";
import { DeskChatHead } from "../desk/desk-room";
import { botGlance, GlancePanel, sceneProjects } from "../desk/glance-panel";
import { DeskThreadList } from "../desk/desk-thread-list";
import { SidebarBots } from "../sidebar-bots";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const HIDE_BOTS_LOOP_MS = 13_000;
/** The operator's words come into the box a letter at a time, then are sent: the post goes in, its reply in progress. */
const TYPE = 400;
const TYPED = 1_600;
const SENT = 1_900;
/** About three seconds on, the bot's reply says it started a session. */
const STARTED = 4_900;
/** 개요 gathers the report the session writes. */
const GATHERED = 6_100;
/** The automation's 08:30 post goes in, and the bot works on it. */
const AUTOMATED = 7_300;
/** The bot has answered the automation's post. */
const BRIEFED = 8_500;
/** The bot says the report is done and asks the operator to look; its tile's dot is the operator's turn. */
const ASKS = 9_700;
/** The moment a still picture shows: both posts, the operator's asking, 개요 with the report, the tile's turn dot. */
export const HIDE_BOTS_STILL_MS = 11_000;

const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
/** The scene's clock in the reader's own time, so a still picture says the same times: the operator posts at 08:20 and the automation at 08:30. */
const NOW = new Date(2026, 11, 6, 8, 20).getTime();
const BRIEFING_AT = new Date(2026, 11, 6, 8, 30).getTime();
const INVEST_ID = "invest";
const AUTOMATION = { kind: "automation" as const, id: "market-briefing", day: "2026-12-06" };
/** The folder the investing bot keeps its notes in. */
const NOTES: DeskThreadProject = { id: "invest-notes", label: "invest-notes", gone: false };
/** The one agent the room's box offers, as the box's agent bar names it. */
const AGENTS: DeskAgent[] = [{ id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus 5.5" }], efforts: [{ id: "high", label: "high" }] }];
/**
 * The reply bar's working line keeps its words and leaves out its owl, which another change takes off the bar; and a
 * post coming into the room rises in at the bottom, as the list draws it.
 */
const ROOM_CSS = `[data-whats-new-scene="hide-bots"] [data-working-owl] { display: none; }
[data-whats-new-scene="hide-bots"] [data-desk-thread-row] { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`;

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, ...part };
}

function row(number: number, text: string, at: number, part: Partial<DeskThreadRow>): DeskThreadRow {
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: part.preview ? at + MINUTE : undefined, agent: "claude", title: text, text, text_cut: false,
    files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "thinking", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1, bot: INVEST_ID, ...part,
  };
}

/** The bot's week as the core counts it. */
function week(): BotWeek {
  const days = [0.3, 0, 0.5, 0.2, 0, 0.4, 0.6].map((share, at) => ({ date: new Date(NOW - (6 - at) * DAY).toISOString().slice(0, 10), micro_usd: Math.round(share * 1_000_000) }));
  return {
    bot: INVEST_ID, micro_usd: 2_000_000, tokens: 420_000, days, models: [], models_more: 0, projects: [], projects_more: 0, costly: [],
    threads: 3, replies: 3, sessions: 2, worked_ms: 18 * MINUTE, missions: 0, missions_ended: 0, unpriced_agents: [], partial: false, waiting: false, stale: false, limited: false,
  };
}
const WEEK = week();

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bots, posts and work, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const invest = bot(INVEST_ID, t("whatsNewScene.hideBots.invest"), { look: { animal: "fox", color: "mustard" }, look_picked: true });
  // The session the post started, which 개요's report row names as where it came from.
  const session: DeskJob = {
    id: "pane:s1", agent_id: null, pane_id: "s1", title: t("whatsNewScene.hideBots.session"), agent_kind: "claude", project: { workspace_id: NOTES.id, label: NOTES.label }, location: { kind: "checkout", label: "main" },
    state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: NOW, read: true, mission: null, workers: [], bot: INVEST_ID, thread: 9,
  };
  const name = t("whatsNewScene.hideBots.report");
  const report: DeskGlanceFile = { id: "report", kind: "doc", label: name, thumb: null, seen: false, pr_state: null, device_id: null, checkout: null, path: name, url: null, pane_id: session.pane_id, thread: 9, bot: INVEST_ID, opened_at_unix_ms: null };
  return {
    hide: bot("hide", "Hide", { default: true }),
    marketing: bot("marketing", t("whatsNewScene.hideBots.marketing"), { look: { animal: "otter", color: "coral" }, look_picked: true }),
    invest, session, report,
    oldPost: t("whatsNewScene.hideBots.oldPost"), oldReply: t("whatsNewScene.hideBots.oldReply"),
    autoName: t("whatsNewScene.hideBots.autoName"), autoPost: t("whatsNewScene.hideBots.autoPost"), autoReply: t("whatsNewScene.hideBots.autoReply"),
    post: t("whatsNewScene.hideBots.post"), started: t("whatsNewScene.hideBots.started"), ask: t("whatsNewScene.hideBots.ask"),
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= ASKS) return "asks";
  if (at >= BRIEFED) return "briefed";
  if (at >= AUTOMATED) return "automated";
  if (at >= GATHERED) return "gathered";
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
  const active = (working ? 1 : 0) + (at >= AUTOMATED && at < BRIEFED ? 1 : 0);
  const tiles = [told.hide, told.invest, told.marketing].map((one) => ({ bot: one, unread: false, turn: asks && one.id === INVEST_ID, working: working && one.id === INVEST_ID }));
  const glance = useMemo(() => botGlance({ files: at >= GATHERED ? [told.report] : [] }, [told.session], INVEST_ID), [at, told]);
  const threads = at >= AUTOMATED ? 3 : at >= SENT ? 2 : 1;
  const parts: DeskBotPart[] = [{ project: NOTES, start: false, threads, recent: [] }];
  const titles: Record<number, string> = { 8: told.oldPost, 9: told.post, 10: told.autoPost };
  const rows = postsAt(at, told);
  const words = typed(told.post, at);
  return (
    <div className={cn("relative flex overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-bots" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      {/* The sidebar's bots as one column of tiles, so the room beside it keeps a post's whole bar at the picture's width. */}
      <div className="flex w-(--size-bot-tile) shrink-0 flex-col border-r border-border bg-sidebar pt-sm">
        <SidebarBots tiles={tiles} selected={INVEST_ID} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col" data-scene-room={INVEST_ID}>
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
          <DeskChatHead bot={told.invest} counts={{ active, asking: asks ? 1 : 0 }} />
        </div>
        {/* Held to the bottom as the room is: a new post comes in under the others, and those past the top move out of view. */}
        <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden" data-scene-posts={rows.map((one) => one.number).join(",")}>
          <DeskThreadList rows={rows} more={false} open={null} jobs={NO_JOBS} bot={told.invest} empty={null} onMore={noop} onOpen={noop} onCancel={noop} />
        </div>
        <div className="shrink-0 px-md pb-md" data-scene-box={words === "" ? "empty" : "typing"}>
          <DeskComposer value={words} draft={{ text: words, mentions: [] }} label={t("desk.composer.labelOf", { name: told.invest.name })} placeholder={t("desk.composer.placeholderOf", { name: told.invest.name })} onChange={noop} onSend={noop}>
            <DeskAgentBar agents={AGENTS} selection={SELECTION} onAgent={noop} onModel={noop} onEffort={noop} />
          </DeskComposer>
        </div>
      </div>
      <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-glance={glance.files.length}>
        <GlancePanel
          glance={glance}
          week={<BotWeekLine read={{ state: "ready", week: WEEK, failed: false }} onOpen={noop} />}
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
 * The room's posts at `at`, oldest first as the room lists them: the earlier one, answered; then the operator's post,
 * in progress, at work, then asking; then the automation's 08:30 post, worked on and answered.
 */
function postsAt(at: number, told: Story): DeskThreadRow[] {
  const earlier = row(8, told.oldPost, NOW - DAY - 2 * 60 * MINUTE, { state: "done", mark: "done", mark_read: true, replies: 1, sessions: 1, preview: { kind: "text", text: told.oldReply } });
  const opener = { ...AUTOMATION, name: told.autoName };
  const briefing = at < AUTOMATED ? null
    : at < BRIEFED ? row(10, told.autoPost, BRIEFING_AT, { opener })
      : row(10, told.autoPost, BRIEFING_AT, { opener, state: "done", mark: "done", replies: 1, sessions: 1, preview: { kind: "text", text: told.autoReply } });
  const post = at < SENT ? null
    : at < STARTED ? row(9, told.post, NOW, {})
      : at < ASKS ? row(9, told.post, NOW, { state: "working", replies: 1, sessions: 1, preview: { kind: "text", text: told.started } })
        : row(9, told.post, NOW, { state: "asking", mark: "turn", unread: true, replies: 2, sessions: 1, preview: { kind: "text", text: told.ask } });
  return [earlier, post, briefing].filter((one): one is DeskThreadRow => one !== null);
}
