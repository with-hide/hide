// What's new scene for many Hide Bots (PRD Hide Bot 2): the operator makes a
// second bot beside Hide, and it works in a room of its own. The sidebar's bot
// tiles hold Hide and 리뷰; `+` makes 배포 점검, whose animal pops in as a tile,
// and its tile opens its room: its face and name at the head, its posts in the
// list, and 개요 at the right. A post goes in and is thought about, the bot
// starts a mission for it and a session for another, and 개요 gathers the
// mission, the session and the file one opened. A second post asks back, the
// tile's dot turns to 내 차례's. It is drawn from the room's own parts and words
// (`SidebarBots`, `BotFace`, `DeskThreadRowView`, `GlancePanel`), and the bots,
// posts and work are examples, never the operator's.

import { useMemo } from "react";
import type { DeskJob } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/translator";
import type { DeskBot, DeskGlance, DeskGlanceFile, DeskMission, DeskThreadRow } from "../../snapshot";
import { BotFace } from "../bot-mark";
import { botGlance, GlancePanel, sceneProjects } from "../desk/glance-panel";
import { DeskThreadRowView } from "../desk/desk-thread-list";
import { SidebarBots } from "../sidebar-bots";
import { ScenePointer } from "./pointer";
import { SCENE_CSS, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const HIDE_BOTS_LOOP_MS = 11_000;
/** The pointer goes to the section's `+` and presses it; the new bot's tile pops in. */
const ADD_POINT = 500;
const ADD = 1_100;
const MADE = 1_500;
/** The pointer presses the new tile, and its room comes forward. */
const OPEN_POINT = 2_100;
const OPENED = 2_700;
/** The first post goes in and is thought about; then it works, a mission and a session started. */
const POSTED = 3_300;
const WORKING = 4_800;
/** 개요 gathers the session's file. */
const FILED = 6_000;
/** The second post asks back; the tile's dot is 내 차례's. */
const ASKS = 7_200;
/** The moment a still picture shows: the room with both posts, 개요 full, the tile's turn dot. */
export const HIDE_BOTS_STILL_MS = 9_000;

const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };
const MINUTE = 60_000;
/** The scene's clock, so a still picture says the same times. */
const NOW = Date.UTC(2026, 11, 3, 6, 10);
const DEPLOY_ID = "deploy";
const MISSION_ID = "mission-126";

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, ...part };
}

function row(number: number, text: string, part: Partial<DeskThreadRow>): DeskThreadRow {
  const at = NOW - (12 - number) * MINUTE;
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: part.preview ? at : undefined, agent: "claude", title: text, text, text_cut: false,
    files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "thinking", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1, bot: DEPLOY_ID, ...part,
  };
}

function card(pane: string, title: string, part: Partial<DeskJob>): DeskJob {
  return {
    id: `pane:${pane}`, agent_id: null, pane_id: pane, title, agent_kind: "claude", project: { workspace_id: "shop-app", label: "shop-app" }, location: { kind: "checkout", label: "main" },
    state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: NOW - 2 * MINUTE, read: true, mission: null, workers: [], bot: DEPLOY_ID, ...part,
  };
}

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bots, posts and work, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const deploy = bot(DEPLOY_ID, t("whatsNewScene.hideBots.deploy"), { look: { animal: "penguin", color: "teal" }, look_picked: true });
  const mission: DeskMission = { id: MISSION_ID, title: t("whatsNewScene.hideBots.mission"), status: "running", done: 1, total: 3, turn: null, delay: null };
  const conductor = card("c1", t("whatsNewScene.hideBots.mission"), { thread: 9, mission, now: t("whatsNewScene.hideBots.conductorNow") });
  const install = card("p2", t("whatsNewScene.hideBots.install"), { thread: 9, now: t("whatsNewScene.hideBots.installNow") });
  const notes: DeskGlanceFile = { id: "notes", kind: "doc", label: t("whatsNewScene.hideBots.file"), thumb: null, seen: false, pr_state: null, device_id: "mac", checkout: "/repo", path: "/repo/notes.md", url: null, pane_id: "p2", thread: 9, bot: DEPLOY_ID, opened_at_unix_ms: NOW - 3 * MINUTE };
  return {
    hide: bot("hide", "Hide", { default: true }),
    review: bot("review", t("whatsNewScene.hideBots.review"), { look: { animal: "otter", color: "coral" }, look_picked: true }),
    deploy, conductor, install, notes,
    post: t("whatsNewScene.hideBots.post"), reply: t("whatsNewScene.hideBots.reply"), askPost: t("whatsNewScene.hideBots.askPost"), ask: t("whatsNewScene.hideBots.ask"),
  };
}
type Story = ReturnType<typeof story>;

export function HideBotsScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const made = at >= MADE;
  const opened = at >= OPENED;
  const asks = at >= ASKS;
  const tiles = [told.hide, told.review, ...(made ? [told.deploy] : [])].map((one) => ({ bot: one, unread: one.id === told.review.id, turn: asks && one.id === DEPLOY_ID, working: at >= POSTED && one.id === DEPLOY_ID }));
  const posts = opened ? postsAt(at, told) : [];
  const glance = useMemo(() => sceneGlance(at, told), [at, told]);
  const titles: Record<number, string> = { 9: told.post, 10: told.askPost };
  const pointer = at < OPEN_POINT
    ? { left: 26, top: 7, shown: at >= ADD_POINT && at < MADE + 300, pressed: at >= ADD }
    : { left: 21, top: 15, shown: at < OPENED + 400, pressed: at >= OPENED };
  return (
    <div className="relative flex aspect-[2/1] overflow-hidden bg-background text-foreground" data-whats-new-scene="hide-bots" data-scene-beat={asks ? "asks" : at >= FILED ? "filed" : at >= WORKING ? "working" : at >= POSTED ? "posted" : opened ? "opened" : made ? "made" : "tiles"} aria-hidden>
      <style>{SCENE_CSS}</style>
      <div className="flex w-(--size-sidebar-min) shrink-0 flex-col border-r border-border bg-sidebar pt-sm">
        <SidebarBots tiles={tiles} selected={opened ? DEPLOY_ID : told.hide.id} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      </div>
      {opened ? (
        <div className="wns-fade flex min-w-0 flex-1 flex-col" data-scene-room={DEPLOY_ID}>
          <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
            <BotFace bot={told.deploy} size="face" />
            <span className="text-body font-semibold">{told.deploy.name}</span>
          </div>
          <ol className="flex min-h-0 flex-1 flex-col">
            {posts.map((one) => (
              <li key={one.number} className="wns-rise">
                <DeskThreadRowView row={one} selected={false} jobs={NO_JOBS} bot={told.deploy} onOpen={noop} />
              </li>
            ))}
          </ol>
        </div>
      ) : (
        <div className="flex-1" />
      )}
      {opened ? (
        <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-glance={glance.missions.length + glance.sessions.length + glance.files.length}>
          <GlancePanel glance={glance} projects={sceneProjects(glance, DEPLOY_ID)} threadLabel={(thread) => `#${thread} ${titles[thread] ?? ""}`} onThread={noop} onMission={noop} onSession={noop} onFile={noop} onFold={noop} />
        </div>
      ) : null}
      <ScenePointer {...pointer} />
    </div>
  );
}

const noop = () => undefined;
const NO_JOBS: Readonly<Record<string, DeskJob>> = {};

/** The room's posts at `at`: the first thought about, then at work with its mission; the second asking back. */
function postsAt(at: number, told: Story): DeskThreadRow[] {
  const first = at < POSTED ? null
    : at < WORKING ? row(9, told.post, {})
      : row(9, told.post, { state: "working", replies: 2, sessions: 2, preview: { kind: "text", text: told.reply } });
  const second = at < ASKS ? null : row(10, told.askPost, { state: "asking", unread: true, mark: "turn", replies: 1, preview: { kind: "text", text: told.ask } });
  return [second, first].filter((one): one is DeskThreadRow => one !== null);
}

/** What 개요 gathers at `at`: nothing before the work starts, then the mission and the session, then the file. */
function sceneGlance(at: number, told: Story) {
  const working = at >= WORKING;
  const glance: DeskGlance = { sessions: working ? [told.install.pane_id!, told.conductor.pane_id!] : [], files: at >= FILED ? [told.notes] : [], files_more: 0 };
  return botGlance(glance, working ? [told.conductor, told.install] : [], DEPLOY_ID);
}
