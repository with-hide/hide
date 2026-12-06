// What's new scene for outside connections (1.4.0), the two kinds side by
// side so the difference reads at a glance. On the left, a bot connection:
// the 투자 bot's room, where a post from the connection `assistant` comes in
// under the operator's, written by it (its letter face and the `외부 연결`
// chip), and the bot answers it there; the connection talks with that one
// bot. On the right, a full connection: its row as Settings › 외부 연결 lists
// it, `nightly`, and under it the work it starts across Hide, agents in two
// projects wearing its owl on their logos, then a mission, while its row
// counts them. Drawn from the screens' own parts and words (`DeskChatHead`,
// `DeskThreadList`, `FullRow`, `SessionRow`, `AgentMark`, `KindIcon`,
// `externalTools.*`); no tool's brand or logo, since the product draws a
// connection by the name it was given; the bots, connections and work are
// examples, never the operator's.

import { useMemo } from "react";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { FullRow } from "../../settings/ExternalToolsTab";
import type { DeskJob } from "../../desk";
import type { AccessConnection, DeskBot, DeskThreadRow } from "../../snapshot";
import { DeskChatHead } from "../desk/desk-room";
import { DeskThreadList } from "../desk/desk-thread-list";
import { KindIcon } from "../kind-mark";
import { SessionRow } from "../session-row";
import { StatusMark } from "../status-mark";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const CONNECTIONS_LOOP_MS = 11_500;
/** The bot connection's post comes into the room; the bot thinks, then answers. */
const POSTED = 1_000;
const ANSWERED = 3_000;
/** The full connection starts work across Hide: an agent, another in a second project, then a mission. */
const FIRST = 4_500;
const SECOND = 5_700;
const MISSION = 6_900;
/** The moment a still picture shows: the answered post on the left, the full connection's work on the right. */
export const CONNECTIONS_STILL_MS = 8_500;

const MINUTE = 60_000;
const NOW = Date.UTC(2026, 11, 6, 9, 10);
const INVEST_ID = "invest";
const BOT_LINK = "assistant";
const FULL_LINK = "nightly";

type Beat = "rooms" | "posted" | "answered" | "work";

function beatOf(at: number): Beat {
  if (at >= FIRST) return "work";
  if (at >= ANSWERED) return "answered";
  return at >= POSTED ? "posted" : "rooms";
}

/** A new row rises once, as it comes in. */
const ROOM_CSS = `[data-whats-new-scene="connections"] [data-desk-thread-row] { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`;

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

function invest(t: Translate): DeskBot {
  return {
    id: INVEST_ID, name: t("whatsNewScene.hideBots.invest"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: null, effort: null,
    selection: { agent: "claude", model: null, effort: null }, project: null, words: "", memory: true, memory_problem: null, threads: 2, running: 0,
  };
}

function row(number: number, text: string, at: number, part: Partial<DeskThreadRow>): DeskThreadRow {
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: part.preview ? at + MINUTE : undefined, agent: "claude", title: text, text, text_cut: false,
    files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "thinking", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1, bot: INVEST_ID, ...part,
  };
}

/** The room's posts, oldest first: the operator's from yesterday, then the bot connection's once it came. */
function posts(at: number, t: Translate): DeskThreadRow[] {
  const yesterday = row(1, t("whatsNewScene.hideBots.oldPost"), NOW - 24 * 60 * MINUTE, { preview: { kind: "text", text: t("whatsNewScene.hideBots.oldReply") }, replies: 1, state: "done", mark: "done", mark_read: true });
  if (at < POSTED) return [yesterday];
  const answered = at >= ANSWERED;
  const written = row(2, t("whatsNewScene.connections.post"), NOW - 2 * MINUTE, {
    opener: { kind: "connection", id: BOT_LINK, name: BOT_LINK },
    ...(answered ? { preview: { kind: "text" as const, text: t("whatsNewScene.connections.reply") }, replies: 1, state: "done" as const, mark: "done" as const } : {}),
  });
  return [yesterday, written];
}

/** The full connection as the core counts it: the agents and missions it started so far, used just now once it works. */
function full(at: number): AccessConnection {
  const agents = (at >= FIRST ? 1 : 0) + (at >= SECOND ? 1 : 0);
  return {
    id: FULL_LINK, name: FULL_LINK, mode: { kind: "full" }, program: `/usr/local/bin/${FULL_LINK}`, created_ms: NOW - 20 * 24 * 60 * MINUTE,
    last_used_ms: at >= FIRST ? NOW : NOW - 18 * 60 * MINUTE, post_count: 0, agent_count: agents, mission_count: at >= MISSION ? 1 : 0,
  };
}

const NO_JOBS: Readonly<Record<string, DeskJob>> = {};

export function ConnectionsScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const bot = useMemo(() => invest(t), [t]);
  const rows = posts(at, t);
  const thinking = at >= POSTED && at < ANSWERED;
  return (
    <div className={cn("relative grid grid-cols-2 divide-x divide-border overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="connections" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      <section className="flex min-w-0 flex-col" data-scene-kind="bot">
        <Kind title={t("externalTools.mode.bot")} />
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-y border-border px-md">
          <DeskChatHead bot={bot} counts={{ active: thinking ? 1 : 0, asking: 0 }} />
        </div>
        {/* Held to the bottom as the room is: a new post comes in under the others. */}
        <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden pb-md" data-scene-posts={rows.map((one) => one.number).join(",")}>
          <DeskThreadList rows={rows} more={false} open={null} jobs={NO_JOBS} bot={bot} empty={null} onMore={noop} onOpen={noop} onCancel={noop} />
        </div>
      </section>
      <section className="flex min-w-0 flex-col" data-scene-kind="full">
        <Kind title={t("externalTools.mode.full")} />
        <div className="border-y border-border">
          <FullRow connection={full(at)} now={NOW} actions={null} />
        </div>
        <ol className="flex flex-col gap-xxs px-sm pt-md" data-scene-work={[at >= FIRST, at >= SECOND, at >= MISSION].filter(Boolean).length}>
          {at >= FIRST ? <Work kind="claude" title={t("whatsNewScene.connections.tests")} place="web-app" /> : null}
          {at >= SECOND ? <Work kind="codex" title={t("whatsNewScene.connections.deps")} place="api" /> : null}
          {at >= MISSION ? (
            <SessionRow className="wns-rise" mark={<KindIcon kind="mission" />} title={t("whatsNewScene.connections.mission")} line={{ text: "web-app" }} />
          ) : null}
        </ol>
      </section>
    </div>
  );
}

/** A column's kind, by the name Settings gives it. */
function Kind({ title }: { title: string }) {
  return <h3 className="px-md py-sm text-subhead font-semibold">{title}</h3>;
}

/** An agent the full connection started, as the sidebar lists it: its logo wearing the connection's owl, its title and its project. */
function Work({ kind, title, place }: { kind: string; title: string; place: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <SessionRow className="wns-rise" hint={t("common.bot.allStarted", { name: FULL_LINK })} mark={<><StatusMark mark="going" /><AgentMark kind={kind} bot={FULL_LINK} /></>} title={title} line={{ text: place }} />
  );
}

const noop = () => undefined;
