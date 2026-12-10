// What's new scene for Hide Bot (beta): a bot is for any work, here an
// investing bot, and it takes work from the operator and on a schedule, one
// readable step at a time. The room of 투자 is open beside Hide and 마케팅 in
// the sidebar's bot tiles, an earlier post in it and its 개요 at the right; the
// room reads like a chat, oldest first, each new post coming in at the bottom
// and the ones above moving up.
// First the pointer opens the box's agent menu, the bar's Claude Code ▾, and
// picks Codex: the bar reads Codex and the bot's next post runs on it. The
// room's box sets the agent of the bot's next post; a thread keeps its agent
// once posted (its own box's agent is fixed), so the switch comes before the
// post. The menu is drawn in the picture with the menu's own classes and
// rows (`menu-styles`, `AgentItemLabel`), since the real one opens in a layer
// outside the picture.
// The operator writes 이번 주 관심 종목 뉴스 정리해 줘 in the room's box and
// sends it; the post's reply is in progress for about three seconds, then the
// bot's reply says it started a session, and 개요 gathers the report file it
// writes. 개요 lists the room's automation, 아침 시장 브리핑, due today at 08:30
// (`GlanceAutomations`, as the room draws it). A clock over the room turns,
// its minute hand and digits counting up to 08:30; then the automation's row
// in 개요 rings for a moment and shows its run mark, and 어제 시장 요약해 줘
// comes into the room at the bottom like any new post, under the automation's
// own outlined face: at its time it talks to the bot by itself. The bot
// answers it, and the row says done, due tomorrow, its last thread the post.
// Then the bot says the report is done and asks the operator to look, its
// tile's dot turning to the operator's turn. The clock is the scene's own,
// standing for the time of day, not a part of the room. The
// working line's owl is left out of the reply bar (another change removes it
// there); its words stay, and the box shows its agent bar without the
// permission menu, so the words read whole at the picture's width. Drawn from
// the room's own parts and words (`SidebarBots`, `DeskChatHead`,
// `DeskThreadList`, `DeskComposer`, `GlancePanel`, `BotWeekLine`); the
// bots, posts and work are examples with no real prices or names of stocks,
// never the operator's.

import { CheckIcon } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import { deskAgentLines, type DeskJob } from "../../desk";
import type { BotWeek } from "../../generated/hided-ws";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { Automation, AutomationRecord, DeskAgent, DeskBot, DeskBotPart, DeskGlanceFile, DeskThreadProject, DeskThreadRow } from "../../snapshot";
import { AgentItemLabel, agentItemName } from "../agent-picker";
import { BotWeekLine } from "../desk/bot-week";
import { DeskAgentBar, DeskComposer } from "../desk/desk-composer";
import { DESK_MENU_DROPDOWN } from "../desk/desk-menu";
import { DeskChatHead } from "../desk/desk-room";
import { nowParts } from "../../deskNow";
import { GlanceAutomations } from "../desk/glance-automations";
import { botGlance, GlancePanel, sceneProjects } from "../desk/glance-panel";
import { DeskThreadList } from "../desk/desk-thread-list";
import { SidebarBots } from "../sidebar-bots";
import { menuCheckRow, menuCheckSlot, menuContent, menuItem } from "../ui/menu-styles";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const HIDE_BOTS_LOOP_MS = 13_000;
/** The pointer goes to the box's agent menu and opens it, then picks Codex; the bar reads Codex, about 1.2 s in all. */
const POINT_AGENT = 100;
const PRESS_AGENT = 550;
const MENU = 600;
const POINT_CODEX = 650;
const PRESS_CODEX = 1_050;
const SWITCHED = 1_200;
/** The operator's words come into the box a letter at a time, then are sent: the post goes in, its reply in progress. */
const TYPE = 1_300;
const TYPED = 2_200;
const SENT = 2_400;
/** About two seconds on, the bot's reply says it started a session. */
const STARTED = 4_200;
/** 개요 gathers the report the session writes. */
const GATHERED = 5_000;
/** The clock reaches 08:30: the automation's row in 개요 rings and runs. */
const DUE = 6_200;
/** How long the row's ring stays before it has faded. */
const RING_MS = 1_600;
/** The automation's post comes into the room, and the bot works on it. */
const AUTOMATED = 6_500;
/** The bot has answered the automation's post; the row says done and due tomorrow. */
const BRIEFED = 8_200;
/** The bot says the report is done and asks the operator to look; its tile's dot is the operator's turn. */
const ASKS = 9_400;
/** The moment a still picture shows: both posts, the operator's asking, 개요 with the report and the automation done, the tile's turn dot. */
export const HIDE_BOTS_STILL_MS = 11_000;

const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };
/** The box's selection once Codex is picked: the agent's own model and effort until its first session. */
const CODEX_SELECTION = { agent: "codex" as const, model: null, effort: null };
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
/** The scene's clock in the reader's own time, so a still picture says the same times: the operator posts at 08:20 and the automation at 08:30. */
const NOW = new Date(2026, 11, 6, 8, 20).getTime();
const BRIEFING_AT = new Date(2026, 11, 6, 8, 30).getTime();
const INVEST_ID = "invest";
const AUTOMATION = { kind: "automation" as const, id: "market-briefing", day: "2026-12-06" };
/** The automation runs every morning at 08:30: today's run is the post, yesterday's the one before. */
const SCHEDULE = { kind: "daily" as const, time: "08:30" };
/** The folder the investing bot keeps its notes in. */
const NOTES: DeskThreadProject = { id: "invest-notes", label: "invest-notes", gone: false };
/** The agents the room's box offers, as the box's agent bar names them. */
const AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus 5.5" }], efforts: [{ id: "high", label: "high" }] },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", models: [], efforts: [] },
];
/**
 * The reply bar's working line keeps its words and leaves out its owl, which another change takes off the bar; and a
 * post coming into the room rises in at the bottom, as the list draws it.
 */
/** The clock's hands move between the frames a playing scene draws, so they turn rather than jump. */
const FRAME_STEP_MS = 100;
const ROOM_CSS = `[data-whats-new-scene="hide-bots"] [data-working-owl] { display: none; }
[data-whats-new-scene="hide-bots"] [data-desk-thread-row] { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }
[data-whats-new-scene="hide-bots"][data-scene-ring="on"] [data-desk-glance-automation] { animation: hbs-ring ${RING_MS}ms ease-out both; }
@keyframes hbs-ring {
  0%, 55% { background: var(--accent); box-shadow: 0 0 0 calc(var(--size-hairline) * 2) var(--primary); }
  100% { background: transparent; box-shadow: 0 0 0 calc(var(--size-hairline) * 2) transparent; }
}
.hbs-hand { transform-box: view-box; transform-origin: center; transition: transform ${FRAME_STEP_MS}ms linear; }
@media (prefers-reduced-motion: reduce) { [data-whats-new-scene="hide-bots"][data-scene-ring="on"] [data-desk-glance-automation] { animation: none; } .hbs-hand { transition: none; } }`;

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, ...part };
}

/**
 * A post in the room at the scene's clock time `at`, its reply a minute after it. A reply bar says how long ago on the
 * reader's own clock (`AgoWords`), so the reply's time is moved by `shift`, which puts the scene's last moment (08:31)
 * at the reader's now: the bar reads 방금 or minutes ago for this morning's replies and a day ago for yesterday's.
 */
function row(number: number, text: string, at: number, part: Partial<DeskThreadRow>, shift: number): DeskThreadRow {
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: part.preview ? at + MINUTE + shift : undefined, agent: "claude", title: text, text, text_cut: false,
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
    id: "pane:s1", agent_id: null, pane_id: "s1", title: t("whatsNewScene.hideBots.session"), agent_kind: "codex", project: { workspace_id: NOTES.id, label: NOTES.label }, location: { kind: "checkout", label: "main" },
    state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: NOW, read: true, mission: null, workers: [], bot: INVEST_ID, thread: 9,
  };
  const name = t("whatsNewScene.hideBots.report");
  const report: DeskGlanceFile = { id: "report", kind: "doc", label: name, thumb: null, seen: false, pr_state: null, device_id: null, checkout: null, path: name, url: null, pane_id: session.pane_id, thread: 9, bot: INVEST_ID, opened_at_unix_ms: null };
  // 08:30 on the reader's own day, so 개요's row reads 오늘 08:30, then 내일 08:30, on the reader's clock.
  const due = new Date();
  due.setHours(8, 30, 0, 0);
  return {
    due: due.getTime(),
    shift: Date.now() - (BRIEFING_AT + MINUTE),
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
  if (at >= DUE) return "due";
  if (at >= GATHERED) return "gathered";
  if (at >= STARTED) return "started";
  if (at >= SENT) return "posted";
  if (at >= TYPE) return "typing";
  return "agent";
}

/** Where the pointer is, by the part's mark: coming in, at the bar's agent menu, then at Codex in it; gone once picked. */
function pointerTarget(at: number): string | null {
  if (at < POINT_AGENT) return null;
  if (at < POINT_CODEX) return '[data-desk-bar="agent"]';
  return '[data-scene-agent-line="codex"]';
}

const pressedAt = (at: number) => [PRESS_AGENT, PRESS_CODEX].some((press) => at >= press && at < press + 250);

/**
 * Where the agent menu stands, in percent of the scene: over the bar's agent menu, its right edge on the menu's, as the
 * real one opens (`align="end"`, `side="top"`). A still picture in a test has no layout and keeps `fallback`.
 */
function useMenuPlace(scene: RefObject<HTMLElement | null>, open: boolean): { right: number; bottom: number } {
  const [place, setPlace] = useState({ right: 40, bottom: 12 });
  useLayoutEffect(() => {
    if (!open || !scene.current) return;
    const root = scene.current.getBoundingClientRect();
    const bar = scene.current.querySelector('[data-desk-bar="agent"]')?.getBoundingClientRect();
    if (!bar || root.width === 0 || root.height === 0) return;
    setPlace({ right: ((root.right - bar.right) / root.width) * 100, bottom: ((root.bottom - bar.top) / root.height) * 100 });
  }, [scene, open]);
  return place;
}

/** The scene's clock in minutes past eight: 20 while the operator posts, then counting up to 30, when the automation is due. */
function minutesAt(at: number): number {
  if (at < SENT) return 20;
  if (at >= DUE) return 30;
  return 20 + (10 * (at - SENT)) / (DUE - SENT);
}

/** A clock over the room, its hands and digits turning up to 08:30; it lights while the automation's row rings. */
function SceneClock({ minutes, lit }: { minutes: number; lit: boolean }) {
  const due = minutes >= 30;
  const digits = `08:${String(Math.floor(minutes)).padStart(2, "0")}`;
  return (
    <span key={lit ? "lit" : "still"} className={cn("pointer-events-none absolute top-lg left-1/2 z-10 flex -translate-x-1/2 items-center gap-sm rounded-full border bg-background py-xs pr-lg pl-xs shadow-md", lit ? "wns-pop border-primary text-foreground" : due ? "border-border text-foreground" : "border-border text-muted-foreground")} data-scene-clock={digits}>
      <svg viewBox="0 0 40 40" className="size-(--size-control-lg)" aria-hidden="true">
        <circle cx="20" cy="20" r="18" fill="none" stroke="currentColor" strokeWidth="2" />
        <line className="hbs-hand" x1="20" y1="20" x2="20" y2="11" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" style={{ transform: `rotate(${(8 + minutes / 60) * 30}deg)` }} />
        <line className="hbs-hand" x1="20" y1="20" x2="20" y2="6" stroke={lit ? "var(--primary)" : "currentColor"} strokeWidth="1.8" strokeLinecap="round" style={{ transform: `rotate(${minutes * 6}deg)` }} />
        <circle cx="20" cy="20" r="2" fill="currentColor" />
      </svg>
      <span className={cn("text-headline tabular-nums", due && "font-semibold")}>{digits}</span>
    </span>
  );
}

export function HideBotsScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const selection = at < SWITCHED ? SELECTION : CODEX_SELECTION;
  const menuOpen = at >= MENU && at < SWITCHED;
  const menu = useMenuPlace(scene, menuOpen);
  const point = usePointerAt(scene, pointerTarget(at), { left: 35, top: 82 }, at);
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
  const automations = useMemo(() => [automationAt(at, told)], [at, told]);
  const ringing = at >= DUE && at < DUE + RING_MS;
  return (
    <div ref={scene} className={cn("relative flex overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="hide-bots" data-scene-beat={beatOf(at)} data-scene-ring={ringing ? "on" : "off"} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      {/* The sidebar's bots as one column of tiles, so the room beside it keeps a post's whole bar at the picture's width. */}
      <div className="flex w-(--size-bot-tile) shrink-0 flex-col border-r border-border bg-sidebar pt-sm">
        <SidebarBots tiles={tiles} selected={INVEST_ID} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col" data-scene-room={INVEST_ID}>
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
          <DeskChatHead bot={told.invest} now={nowParts({ asking: asks ? 1 : 0, reads: 0, active })} />
        </div>
        {/* Held to the bottom as the room is: a new post comes in under the others, and those past the top move out of view. */}
        <div className="relative flex min-h-0 flex-1 flex-col justify-end overflow-hidden" data-scene-posts={rows.map((one) => one.number).join(",")}>
          <SceneClock minutes={minutesAt(at)} lit={ringing} />
          <DeskThreadList rows={rows} more={false} open={null} jobs={NO_JOBS} bot={told.invest} empty={null} onMore={noop} onOpen={noop} onCancel={noop} />
        </div>
        <div className="shrink-0 px-md pb-md" data-scene-box={words === "" ? "empty" : "typing"}>
          <DeskComposer value={words} draft={{ text: words, mentions: [] }} label={t("desk.composer.labelOf", { name: told.invest.name })} placeholder={t("desk.composer.placeholderOf", { name: told.invest.name })} onChange={noop} onSend={noop}>
            <DeskAgentBar agents={AGENTS} selection={selection} onAgent={noop} onModel={noop} onEffort={noop} />
          </DeskComposer>
        </div>
      </div>
      <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-glance={glance.files.length}>
        <GlancePanel
          glance={glance}
          week={<BotWeekLine read={{ state: "ready", week: WEEK, failed: false }} onOpen={noop} />}
          projects={sceneProjects(glance, parts)}
          automations={<GlanceAutomations automations={automations} desk={null} onOpen={noop} newForm={null} onAction={noop} />}
          threadLabel={(thread) => `#${thread} ${titles[thread] ?? ""}`}
          onMission={noop}
          onFile={noop}
          onFold={noop}
        />
      </div>
      {menuOpen ? <AgentMenu at={at} place={menu} /> : null}
      <ScenePointer {...point} shown={at < TYPE} pressed={pressedAt(at)} />
    </div>
  );
}

/**
 * The box's agent menu as it opens over the bar: each agent's line with its mark, Claude Code's checked, Codex's lit once
 * the pointer is on it; under the pointer, which the real menu's layer would cover.
 */
function AgentMenu({ at, place }: { at: number; place: { right: number; bottom: number } }) {
  const { lines, showLeft } = deskAgentLines(AGENTS, null);
  return (
    <div className={cn(menuContent, DESK_MENU_DROPDOWN, "wns-fade absolute z-0 mb-sm")} style={{ right: `${place.right}%`, bottom: `${place.bottom}%` }} data-scene-agent-menu="">
      {lines.map((line) => {
        const checked = line.agent === SELECTION.agent;
        const lit = line.agent === "codex" && at >= POINT_CODEX + 400;
        return (
          <div key={line.agent} role="menuitemradio" aria-checked={checked} data-state={checked ? "checked" : "unchecked"} data-highlighted={lit ? "" : undefined} className={cn(menuItem, menuCheckRow)} data-scene-agent-line={line.agent}>
            <span className={menuCheckSlot}>{checked ? <CheckIcon className="size-(--size-icon-sm)" /> : null}</span>
            <AgentItemLabel kind={line.agent} label={agentItemName(line.agent, showLeft)} profile={line.name} className="truncate" />
          </div>
        );
      })}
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
  // Yesterday's post ran on Claude Code; the posts after the switch run on Codex.
  const earlier = row(8, told.oldPost, NOW - DAY - 2 * 60 * MINUTE, { state: "done", mark: "done", mark_read: true, replies: 1, sessions: 1, preview: { kind: "text", text: told.oldReply } }, told.shift);
  const opener = { ...AUTOMATION, name: told.autoName };
  const codex = { agent: "codex" as const };
  const briefing = at < AUTOMATED ? null
    : at < BRIEFED ? row(10, told.autoPost, BRIEFING_AT, { ...codex, opener }, told.shift)
      : row(10, told.autoPost, BRIEFING_AT, { ...codex, opener, state: "done", mark: "done", replies: 1, sessions: 1, preview: { kind: "text", text: told.autoReply } }, told.shift);
  const post = at < SENT ? null
    : at < STARTED ? row(9, told.post, NOW, codex, told.shift)
      : at < ASKS ? row(9, told.post, NOW, { ...codex, state: "working", replies: 1, sessions: 1, preview: { kind: "text", text: told.started } }, told.shift)
        : row(9, told.post, NOW, { ...codex, state: "asking", mark: "turn", unread: true, replies: 2, sessions: 1, preview: { kind: "text", text: told.ask } }, told.shift);
  return [earlier, post, briefing].filter((one): one is DeskThreadRow => one !== null);
}

/**
 * The room's automation as 개요 lists it at `at`: due today at 08:30 with yesterday's run done; running from 08:30, its
 * run naming the post once it lands; then done, due tomorrow, its last thread the post.
 */
function automationAt(at: number, told: Story): Automation {
  const running = at >= DUE && at < BRIEFED;
  const yesterday: AutomationRecord = { kind: "run", number: 11, trigger: "scheduled", started_at_unix_ms: told.due - DAY, ended_at_unix_ms: told.due - DAY + 3 * MINUTE, state: "succeeded", attempt: 1, seen: true, opened: false, resumable: false, conversation_missing: false, thread: { number: 7, bot: INVEST_ID, state: "done" } };
  const today: AutomationRecord = {
    kind: "run", number: 12, trigger: "scheduled", started_at_unix_ms: told.due, state: at >= BRIEFED ? "succeeded" : "running", attempt: 1, seen: false, opened: false, resumable: false, conversation_missing: false,
    thread: at >= AUTOMATED ? { number: 10, bot: INVEST_ID, state: at >= BRIEFED ? "done" : "working" } : undefined,
  };
  return {
    id: AUTOMATION.id, name: told.autoName, task: told.autoPost, schedule: SCHEDULE, reads_as: SCHEDULE,
    next_run_at_unix_ms: at < DUE ? told.due : running ? null : told.due + DAY, agent: { kind: "codex" }, bot: { id: INVEST_ID },
    running, done: false, unseen: 0, records: at >= DUE ? [today, yesterday] : [yesterday],
  };
}
