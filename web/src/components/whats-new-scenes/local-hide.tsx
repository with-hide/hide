// What's new scene for calling Hide from other AI tools: inside this computer they reach all of Hide, from outside an
// assistant reaches one Hide bot. One boundary holds this computer: its four AI tools (Claude, the Codex app, Orca,
// Herdr), which run `hide` directly as the operator with no connection (`hide guide bots`), and a small Hide window,
// its sidebar's 에이전트, 미션, 자동화 and 봇 beside the 투자 bot's room. As each tool's command lands, the part of Hide
// it touched lights or gains its row: Claude starts an agent, Codex reads the agent list, Orca hands the 투자 bot work,
// Herdr adds an automation. Outside the boundary stand the assistants on a bot connection: Pickle's line crosses into
// the 투자 bot's room alone, whose `개요 › 외부 대화` (`OutsideTalks`) lists Pickle's thread over Orca's; Muse and
// Claude Duet stay muted. Parent and Conductor roles keep their own sessions, so none is drawn. Drawn from the room's
// own parts and words (`DeskChatHead`, `GlancePageFrame`, `GlanceGroup`, `ThreadRowView`, `StatusMark`, `AgentLogo`,
// `KindIcon`, `AutomationMark`, `BotFace`); each tool's own mark: Claude's and Codex's as Hide bundles them
// (`agentLogo`), Orca's app icon and Herdr's logo as their repositories publish them, and the assistants' App Store
// icons, the same files the connections scene uses, all copied small beside this file. The names and the work are
// examples, never the operator's.

import { useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { agentProductName } from "../../agentAdapters";
import { agentLogo } from "../../agentLogos";
import { nowParts } from "../../deskNow";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot, DeskThreadOpener, DeskThreadRow } from "../../snapshot";
import { rowWords } from "../../talkLines";
import { AgentLogo } from "../agent-logo";
import { AutomationMark } from "../automation-mark";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { DeskChatHead } from "../desk/desk-room";
import { GlanceGroup, GlancePageFrame } from "../desk/glance-panel";
import { ThreadMark } from "../desk/thread-mark";
import { ThreadRowView } from "../desk/thread-row";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import { sceneThread } from "./bot-talk";
import claudeDuetIcon from "./claude-duet.png";
import herdrIcon from "./herdr.svg";
import museIcon from "./muse.png";
import orcaIcon from "./orca.png";
import pickleIcon from "./pickle.png";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const LOCAL_HIDE_LOOP_MS = 8_000;
/** When each tool's command lands, in the tiles' order: Claude, Codex, Orca, Herdr. */
const LANDS = [600, 1_200, 1_800, 2_400];
/** How long the part a command touched stays lit: until the next command lands, so one part lights at a time. */
const LIT_MS = 600;
/** Pickle, outside, hands the 투자 bot work; its words reach the bot's room. */
const PICKLE_SENDS = 3_200;
const PICKLE_LANDS = 3_800;
/** The moment a still picture shows: every tool's part of Hide, and Pickle's thread in the 투자 room. */
export const LOCAL_HIDE_STILL_MS = 5_500;

const MINUTE = 60_000;
const INVEST_ID = "invest";
const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
type Tool = { name: string; icon: string | null; result: string; lands: number };
/** A thread a post from outside the room opened, as 외부 대화 lists it. */
type Talk = { opener: DeskThreadOpener; source: "program" | "connection"; place: string; title: string; working: string; thread: number; lands: number; at_ms: number };

/** The scene's tools, assistants, Hide and posts, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const now = Date.now();
  const face = (id: string, name: string, look: DeskBotFaceOf["look"]): DeskBotFaceOf => ({ default: id === "hide", name, look, photo: null });
  const invest: DeskBot = {
    id: INVEST_ID, name: t("whatsNewScene.hideBots.invest"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const tools: Tool[] = [
    { name: "Claude", icon: agentLogo("claude"), result: t("whatsNewScene.localHide.spawned"), lands: LANDS[0]! },
    { name: "Codex", icon: agentLogo("codex"), result: t("whatsNewScene.localHide.listed"), lands: LANDS[1]! },
    { name: "Orca", icon: orcaIcon, result: t("whatsNewScene.localHide.handed"), lands: LANDS[2]! },
    { name: "Herdr", icon: herdrIcon, result: t("whatsNewScene.localHide.automated"), lands: LANDS[3]! },
  ];
  // Pickle reads 피클 in Korean; Muse and Claude Duet read the same in every language.
  const pickle = t("whatsNewScene.localHide.pickle");
  const orca: Talk = { opener: { kind: "operator", from: "Orca" }, source: "program", place: "Orca", title: t("whatsNewScene.hideBots.session"), working: t("whatsNewScene.hideBots.reading"), thread: 21, lands: LANDS[2]!, at_ms: now - 2 * MINUTE };
  const outside: Talk = { opener: { kind: "connection", id: "pickle", name: pickle }, source: "connection", place: pickle, title: t("whatsNewScene.localHide.briefTitle"), working: t("whatsNewScene.localHide.briefWorking"), thread: 22, lands: PICKLE_LANDS, at_ms: now };
  return {
    invest, tools, pickle, orca, outside, others: [{ name: "Muse", icon: museIcon }, { name: "Claude Duet", icon: claudeDuetIcon }],
    bots: [face("hide", "Hide", null), face(INVEST_ID, invest.name, invest.look), face("marketing", t("whatsNewScene.hideBots.marketing"), { animal: "otter", color: "coral" })],
    oldAgent: t("whatsNewScene.conversation.title"), newAgent: t("whatsNewScene.localHide.newAgent"),
    mission: t("whatsNewScene.missionRepos.title"), oldAutomation: t("whatsNewScene.hideBots.autoName"), newAutomation: t("whatsNewScene.localHide.newAutomation"),
  };
}

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= PICKLE_LANDS) return "outside-in";
  if (at >= PICKLE_SENDS) return "outside-sends";
  if (at >= LANDS[0]!) return "inside";
  return "still";
}

/** Whether the part a command touched at `lands` is lit at `at`. */
const litAt = (at: number, lands: number) => at >= lands && at < lands + LIT_MS;

export function LocalHideScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const link = useLink(scene, at);
  const [claude, codex, orca, herdr] = told.tools as [Tool, Tool, Tool, Tool];
  const reached = at >= PICKLE_SENDS;
  const talks = [told.outside, told.orca].filter((talk) => at >= talk.lands);
  return (
    <div ref={scene} className={cn("relative flex gap-md overflow-hidden bg-background p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene="local-hide" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {/* This computer: its AI tools and Hide, one boundary around them. */}
      <section className="flex min-w-0 flex-1 flex-col gap-md rounded-xl border border-dashed border-muted-foreground p-md" data-scene-side="local">
        <SideHead name={t("whatsNewScene.localHide.thisComputer")} note={t("whatsNewScene.localHide.whole")} />
        <div className="flex justify-around">
          {told.tools.map((tool) => <ToolTile key={tool.name} tool={tool} at={at} />)}
        </div>
        {/* A small Hide window: its sidebar's parts beside the 투자 bot's room. */}
        <div className="flex min-h-0 flex-1 overflow-hidden rounded-lg border border-border shadow-raised" data-scene-hide="true">
          <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col gap-md overflow-hidden border-r border-border bg-sidebar p-sm">
            <Part name={t("whatsNewScene.localHide.agents")} lit={litAt(at, codex.lands)} part="agents">
              <Row mark={<StatusMark mark="going" />} lead={<AgentLogo agent="codex" size="sm" />} title={told.oldAgent} />
              {at >= claude.lands ? <Row mark={<StatusMark mark="going" />} lead={<AgentLogo agent="claude" size="sm" />} title={told.newAgent} lit={litAt(at, claude.lands)} added /> : null}
            </Part>
            <Part name={t("whatsNewScene.localHide.missions")} part="missions">
              <Row mark={<StatusMark mark="going" />} lead={<KindIcon kind="mission" className="size-(--size-icon)" />} title={told.mission} />
            </Part>
            <Part name={t("whatsNewScene.localHide.automations")} part="automations">
              <Row lead={<AutomationMark />} title={told.oldAutomation} />
              {at >= herdr.lands ? <Row lead={<AutomationMark />} title={told.newAutomation} lit={litAt(at, herdr.lands)} added /> : null}
            </Part>
            <Part name={t("whatsNewScene.localHide.bots")} part="bots">
              {told.bots.map((bot) => <Row key={bot.name} lead={<BotFace bot={bot} size="row" />} title={bot.name} lit={bot.name === told.invest.name && (litAt(at, orca.lands) || litAt(at, PICKLE_LANDS))} selected={bot.name === told.invest.name} />)}
            </Part>
          </div>
          <div className="flex min-w-0 flex-1 flex-col" data-scene-room={INVEST_ID}>
            <div className={cn("flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md", litAt(at, PICKLE_LANDS) && "bg-accent")} data-scene-room-head="true">
              <DeskChatHead bot={told.invest} now={nowParts({ asking: 0, reads: 0, active: talks.length })} />
            </div>
            <GlancePageFrame title={t("ask.overview.titleNone")} onBack={noop} onFold={noop}>
              <>
                {talks.length === 0 ? <p className="text-body text-muted-foreground">{t("externalTools.overview.empty")}</p> : null}
                {talks.map((talk) => <Place key={talk.place} talk={talk} />)}
              </>
            </GlancePageFrame>
          </div>
        </div>
      </section>
      {/* Outside this computer: the assistants on a bot connection, to one bot alone. */}
      <section className="flex w-(--size-bot-tile) shrink-0 flex-col justify-center gap-md" data-scene-side="outside">
        <SideHead name={t("externalTools.dialog.outside")} note={`${t("externalTools.mode.bot")} · ${t("whatsNewScene.connections.onlyBot")}`} />
        <div className="flex flex-col items-start gap-xs" data-scene-assistant="pickle" data-scene-assistant-lit={reached ? "true" : "false"}>
          <span className="flex items-center gap-xs"><Icon src={pickleIcon} lit={reached} data-scene-link-from="true" />{reached ? <StatusMark mark="going" /> : null}</span>
          <span className="text-body font-semibold">{told.pickle}</span>
        </div>
        {told.others.map((other) => (
          <div key={other.name} className="flex flex-col items-start gap-xs opacity-(--opacity-dimmed)" data-scene-assistant={other.name}>
            <Icon src={other.icon} lit={false} />
            <span className="text-caption text-muted-foreground">{other.name}</span>
          </div>
        ))}
      </section>
      {/* Pickle's bot connection: one line across the boundary into the 투자 bot's room, and nowhere else in Hide. */}
      {link ? (
        <svg className="pointer-events-none absolute inset-0 size-full" viewBox="0 0 100 100" preserveAspectRatio="none" data-scene-link={reached ? "lit" : "still"}>
          <line x1={link.x1} y1={link.y1} x2={link.x2} y2={link.y2} stroke={reached ? "var(--primary)" : "var(--muted-foreground)"} strokeWidth="1.5" strokeDasharray="4 3" vectorEffect="non-scaling-stroke" />
        </svg>
      ) : null}
    </div>
  );
}

/**
 * Where Pickle's line runs, in percent of the scene: from Pickle's icon to the 투자 room's head. A still picture in a
 * test has no layout and draws none.
 */
function useLink(scene: RefObject<HTMLElement | null>, at: number): { x1: number; y1: number; x2: number; y2: number } | null {
  const [link, setLink] = useState<{ x1: number; y1: number; x2: number; y2: number } | null>(null);
  useLayoutEffect(() => {
    const root = scene.current?.getBoundingClientRect();
    const from = scene.current?.querySelector("[data-scene-link-from]")?.getBoundingClientRect();
    const to = scene.current?.querySelector("[data-scene-room-head]")?.getBoundingClientRect();
    if (!root || !from || !to || root.width === 0 || root.height === 0) return;
    const x = (value: number) => ((value - root.left) / root.width) * 100;
    const y = (value: number) => ((value - root.top) / root.height) * 100;
    const next = { x1: x(from.left), y1: y(from.top + from.height / 2), x2: x(to.right), y2: y(to.top + to.height / 2) };
    setLink((was) => (was && Math.abs(was.x1 - next.x1) + Math.abs(was.y1 - next.y1) + Math.abs(was.x2 - next.x2) + Math.abs(was.y2 - next.y2) < 0.5 ? was : next));
  }, [scene, at]);
  return link;
}

/** A side's name, and under it how it reaches Hide. */
function SideHead({ name, note }: { name: string; note: string }) {
  return (
    <p className="flex min-w-0 flex-col text-caption">
      <span className="font-semibold text-foreground">{name}</span>
      <span className="break-keep text-muted-foreground" data-scene-side-note="true">{note}</span>
    </p>
  );
}

/** A tool of this computer: its own mark and name, and once its command lands, what it did. */
function ToolTile({ tool, at }: { tool: Tool; at: number }) {
  const landed = at >= tool.lands;
  return (
    <div className="flex flex-col items-center gap-xs" data-scene-tool={tool.name} data-scene-tool-landed={landed ? "true" : "false"}>
      <Icon src={tool.icon} lit={litAt(at, tool.lands)} />
      <span className="text-caption text-subtle-foreground">{tool.name}</span>
      <span className={cn("text-body font-semibold", landed ? "wns-fade text-foreground" : "invisible")} data-scene-result={tool.name}>{tool.result}</span>
    </div>
  );
}

/** An app's own mark, rounded as an app icon is; ringed while it acts. */
function Icon({ src, lit, ...data }: { src: string | null; lit: boolean } & Record<`data-${string}`, string>) {
  return (
    <span key={lit ? "lit" : "still"} className={cn("flex size-(--size-control-lg) shrink-0 overflow-hidden rounded-md bg-(--logo-plate)", lit && "wns-pop ring-2 ring-primary")} {...data}>
      {src ? <img src={src} alt="" className="size-full object-contain" draggable={false} /> : null}
    </span>
  );
}

/** One of the sidebar's parts under its name; the whole part lights when a command reads it. */
function Part({ name, lit = false, part, children }: { name: string; lit?: boolean; part: string; children: ReactNode }) {
  return (
    <div className={cn("flex flex-col gap-xxs rounded-md", lit && "wns-fade bg-accent ring-1 ring-primary")} data-scene-part={part} data-scene-part-lit={lit ? "true" : "false"}>
      <span className="px-xs text-caption text-muted-foreground">{name}</span>
      {children}
    </div>
  );
}

/** A sidebar row: its state mark, its lead mark and its title; lit when a command adds or touches it. */
function Row({ mark = null, lead, title, lit = false, added = false, selected = false }: { mark?: ReactNode; lead: ReactNode; title: string; lit?: boolean; added?: boolean; selected?: boolean }) {
  return (
    <div className={cn("flex h-(--size-control) min-w-0 items-center gap-xs rounded-md px-xs text-body", selected && "bg-accent", lit && "ring-1 ring-primary", added && "wns-rise")} data-scene-row={title} data-scene-row-lit={lit ? "true" : "false"}>
      {mark ? <span className="flex size-(--size-icon) shrink-0 items-center justify-center">{mark}</span> : null}
      <span className="flex shrink-0 items-center">{lead}</span>
      <span className="truncate">{title}</span>
    </div>
  );
}

/** One place in 외부 대화, as `OutsideTalks` draws it: its name and how many threads came, over their rows. */
function Place({ talk }: { talk: Talk }) {
  const { t } = useInterfaceTranslation();
  const row = threadOf(talk);
  const words = rowWords(row, { live: null, ask: null, resting: null, mission: null, agent: agentProductName(row.agent) ?? "", jobs: {} }, t);
  return (
    <GlanceGroup name={talk.place} end={<span className="shrink-0 tabular-nums">1</span>} label={talk.place} data-scene-place={talk.source}>
      <div className="wns-rise">
        <ThreadRowView number={row.number} title={row.title} mark={<ThreadMark row={row} />} words={words} row={row} onOpen={noop} />
      </div>
    </GlanceGroup>
  );
}

/** The thread a post from outside the room opened, at work. */
function threadOf(talk: Talk): DeskThreadRow {
  return sceneThread(talk.thread, INVEST_ID, talk.title, talk.at_ms, 1, { opener: talk.opener, origin: undefined, source: talk.source, sessions: 1, state: "thinking", mark: "going", working_line: talk.working });
}

const noop = () => undefined;
