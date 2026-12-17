// What's new scene for calling Hide from other AI tools: inside this computer they reach all of Hide, from outside an
// assistant reaches one Hide bot. Hide is one square in four parts, 에이전트, 미션, 자동화 and 봇, each with a row or a
// mark of its own (the operator chose this four-part square for this card). Inside the boundary of this computer, its
// four AI tools run `hide` directly as the operator with no connection (`hide guide bots`): each one's line meets the
// whole square, which lights as its command lands, and the part it touched lights with what it did: Claude starts an
// agent, Codex reads the agent list, Orca hands the 투자 bot work, and the fourth adds an automation. Outside the
// boundary stand the assistants on a bot connection: Pickle's line crosses into the 봇 part alone, Muse and Claude Duet
// muted, and the other three parts stay out of their reach. Parent and Conductor roles keep their own sessions, so
// none is drawn. The parts' rows are the app's own marks (`StatusMark`, `AgentLogo`, `KindIcon`, `AutomationMark`,
// `BotFace`); each tool's mark is its own: Claude's and Codex's as Hide bundles them (`agentLogo`), Orca's app icon and
// the fourth's logo as their repositories publish them, and the assistants' App Store icons, the same files the
// connections scene uses, all copied small beside this file. The names and the work are examples, never the operator's.

import { useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { agentLogo } from "../../agentLogos";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { AgentLogo } from "../agent-logo";
import { AutomationMark } from "../automation-mark";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import claudeDuetIcon from "./claude-duet.png";
import herdrIcon from "./herdr.svg";
import museIcon from "./muse.png";
import orcaIcon from "./orca.png";
import pickleIcon from "./pickle.png";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const LOCAL_HIDE_LOOP_MS = 7_000;
/** When each tool's command lands, in the tiles' order. */
const LANDS = [600, 1_200, 1_800, 2_400];
/** How long what a command reached stays lit: until the next command lands, so one part lights at a time. */
const LIT_MS = 600;
/** Pickle, outside, hands the 투자 bot work: its line lights, then the 봇 part. */
const PICKLE_SENDS = 3_200;
const PICKLE_LANDS = 3_600;
/** The moment a still picture shows: every tool's result, every part's new row, Pickle's line lit into the 봇 part. */
export const LOCAL_HIDE_STILL_MS = 4_600;

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
type Quadrant = "agents" | "missions" | "automations" | "bots";
type Tool = { name: string; icon: string | null; result: string; lands: number; touches: Quadrant };
type Line = { id: string; x1: number; y1: number; x2: number; y2: number };

/** The scene's tools, assistants and Hide's parts, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const face = (name: string, look: DeskBotFaceOf["look"], own = false): DeskBotFaceOf => ({ default: own, name, look, photo: null });
  const tools: Tool[] = [
    { name: "Claude", icon: agentLogo("claude"), result: t("whatsNewScene.localHide.spawned"), lands: LANDS[0]!, touches: "agents" },
    { name: "Codex", icon: agentLogo("codex"), result: t("whatsNewScene.localHide.listed"), lands: LANDS[1]!, touches: "agents" },
    { name: "Orca", icon: orcaIcon, result: t("whatsNewScene.localHide.handed"), lands: LANDS[2]!, touches: "bots" },
    { name: "Herdr", icon: herdrIcon, result: t("whatsNewScene.localHide.automated"), lands: LANDS[3]!, touches: "automations" },
  ];
  return {
    tools,
    // Pickle reads 피클 in Korean; Muse and Claude Duet read the same in every language.
    pickle: t("whatsNewScene.localHide.pickle"),
    others: [{ name: "Muse", icon: museIcon }, { name: "Claude Duet", icon: claudeDuetIcon }],
    invest: face(t("whatsNewScene.hideBots.invest"), { animal: "fox", color: "mustard" }),
    bots: [face("Hide", null, true), face(t("whatsNewScene.hideBots.marketing"), { animal: "otter", color: "coral" })],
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

/** Whether what a command reached at `lands` is lit at `at`. */
const litAt = (at: number, lands: number) => at >= lands && at < lands + LIT_MS;

export function LocalHideScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const lines = useLines(scene, at);
  const landing = told.tools.find((tool) => litAt(at, tool.lands)) ?? null;
  const lit = (part: Quadrant) => landing?.touches === part || (part === "bots" && litAt(at, PICKLE_LANDS));
  const [claude, , , fourth] = told.tools as [Tool, Tool, Tool, Tool];
  const reached = at >= PICKLE_SENDS;
  const pickleLine = lines.find((line) => line.id === "pickle");
  return (
    <div ref={scene} className={cn("relative flex gap-lg overflow-hidden bg-background p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene="local-hide" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {/* This computer: its AI tools and Hide, one boundary around them. */}
      <section className="flex min-w-0 flex-1 flex-col gap-md rounded-xl border border-dashed border-muted-foreground p-md" data-scene-side="local">
        <SideHead name={t("whatsNewScene.localHide.thisComputer")} note={t("whatsNewScene.localHide.whole")} />
        <div className="grid grid-cols-4 gap-xs">
          {told.tools.map((tool) => <ToolTile key={tool.name} tool={tool} at={at} />)}
        </div>
        <div className="flex min-h-0 flex-1 items-end justify-center pt-xl">
          {/* Hide: one square, four parts. */}
          <div key={landing?.name ?? "still"} className={cn("grid aspect-square h-full max-w-full grid-cols-2 grid-rows-2 overflow-hidden rounded-xl border border-border bg-card shadow-raised", landing && "wns-fade ring-2 ring-primary")} data-scene-square={landing ? "lit" : "still"}>
            <Part name={t("whatsNewScene.localHide.agents")} part="agents" lit={lit("agents")}>
              <Row mark={<StatusMark mark="going" />} lead={<AgentLogo agent="codex" size="sm" />} title={told.oldAgent} />
              {at >= claude.lands ? <Row mark={<StatusMark mark="going" />} lead={<AgentLogo agent="claude" size="sm" />} title={told.newAgent} added /> : null}
            </Part>
            <Part name={t("whatsNewScene.localHide.missions")} part="missions" lit={false}>
              <Row mark={<StatusMark mark="going" />} lead={<KindIcon kind="mission" className="size-(--size-icon)" />} title={told.mission} />
            </Part>
            <Part name={t("whatsNewScene.localHide.automations")} part="automations" lit={lit("automations")}>
              <Row lead={<AutomationMark />} title={told.oldAutomation} />
              {at >= fourth.lands ? <Row lead={<AutomationMark />} title={told.newAutomation} added /> : null}
            </Part>
            <Part name={t("whatsNewScene.localHide.bots")} part="bots" lit={lit("bots")}>
              <div className="flex flex-1 items-center justify-around">
                {[told.bots[0]!, told.invest, told.bots[1]!].map((bot) => <BotTile key={bot.name} bot={bot} lit={bot === told.invest} />)}
              </div>
            </Part>
          </div>
        </div>
      </section>
      {/* Outside this computer: the assistants on a bot connection, to one bot alone. */}
      <section className="flex w-max shrink-0 flex-col justify-end gap-lg px-lg pb-xxl" data-scene-side="outside">
        <SideHead name={t("externalTools.dialog.outside")} note={`${t("externalTools.mode.bot")} · ${t("whatsNewScene.connections.onlyBot")}`} />
        <div className="flex items-center gap-sm" data-scene-assistant="pickle" data-scene-assistant-lit={reached ? "true" : "false"}>
          <Icon src={pickleIcon} lit={reached} data-scene-link-from="true" />
          <span className="text-body font-semibold">{told.pickle}</span>
          {reached ? <StatusMark mark="going" /> : null}
        </div>
        {/* Room under Pickle for its line's 봇 연결, set under Pickle where the line starts, clear of the others' icons. */}
        <div className="mt-xxl flex flex-col gap-lg">
          {told.others.map((other) => (
            <div key={other.name} className="flex items-center gap-sm opacity-(--opacity-dimmed)" data-scene-assistant={other.name}>
              <Icon src={other.icon} lit={false} />
              <span className="text-body text-muted-foreground">{other.name}</span>
            </div>
          ))}
        </div>
      </section>
      {/* The lines: each tool to the whole square; Pickle across the boundary to the 봇 part alone. */}
      {lines.length > 0 ? (
        <svg className="pointer-events-none absolute inset-0 size-full" viewBox="0 0 100 100" preserveAspectRatio="none" data-scene-lines={lines.length}>
          {lines.map((line) => {
            const on = line.id === "pickle" ? reached : at >= (told.tools.find((tool) => tool.name === line.id)?.lands ?? Infinity);
            return <line key={line.id} x1={line.x1} y1={line.y1} x2={line.x2} y2={line.y2} stroke={on ? "var(--primary)" : "var(--muted-foreground)"} strokeOpacity={on ? 1 : 0.5} strokeWidth="1.5" strokeDasharray={line.id === "pickle" ? "4 3" : undefined} vectorEffect="non-scaling-stroke" />;
          })}
        </svg>
      ) : null}
      {pickleLine ? (
        <span className={cn("pointer-events-none absolute whitespace-nowrap pt-xl text-caption font-semibold", reached ? "text-foreground" : "text-muted-foreground")} style={{ left: `${pickleLine.x1}%`, top: `${pickleLine.y1}%` }} data-scene-link-label="true">{t("externalTools.mode.bot")}</span>
      ) : null}
    </div>
  );
}

/**
 * Where the lines run, in percent of the scene: each tool straight down to the square's top edge, and Pickle's icon to
 * the 봇 part's right edge. A still picture in a test has no layout and draws none.
 */
function useLines(scene: RefObject<HTMLElement | null>, at: number): Line[] {
  const [lines, setLines] = useState<Line[]>([]);
  useLayoutEffect(() => {
    const root = scene.current?.getBoundingClientRect();
    const square = scene.current?.querySelector("[data-scene-square]")?.getBoundingClientRect();
    const bots = scene.current?.querySelector('[data-scene-part="bots"]')?.getBoundingClientRect();
    const pickle = scene.current?.querySelector("[data-scene-link-from]")?.getBoundingClientRect();
    if (!scene.current || !root || !square || !bots || !pickle || root.width === 0 || root.height === 0) return;
    const x = (value: number) => ((value - root.left) / root.width) * 100;
    const y = (value: number) => ((value - root.top) / root.height) * 100;
    const next: Line[] = [...scene.current.querySelectorAll<HTMLElement>("[data-scene-tool]")].map((tool) => {
      const box = tool.getBoundingClientRect();
      const across = Math.min(Math.max(box.left + box.width / 2, square.left + 16), square.right - 16);
      return { id: tool.dataset.sceneTool!, x1: x(box.left + box.width / 2), y1: y(box.bottom + 4), x2: x(across), y2: y(square.top) };
    });
    next.push({ id: "pickle", x1: x(pickle.left - 4), y1: y(pickle.top + pickle.height / 2), x2: x(bots.right), y2: y(bots.top + bots.height / 2) });
    setLines((was) => (was.length === next.length && was.every((line, index) => Math.abs(line.x1 - next[index]!.x1) + Math.abs(line.y1 - next[index]!.y1) + Math.abs(line.x2 - next[index]!.x2) + Math.abs(line.y2 - next[index]!.y2) < 0.5) ? was : next));
  }, [scene, at]);
  return lines;
}

/** A side's name, and under it how it reaches Hide, on one line. */
function SideHead({ name, note }: { name: string; note: string }) {
  return (
    <p className="flex flex-col text-caption">
      <span className="font-semibold text-foreground">{name}</span>
      <span className="whitespace-nowrap text-muted-foreground" data-scene-side-note="true">{note}</span>
    </p>
  );
}

/** A tool of this computer: its own mark and name, and once its command lands, what it did. */
function ToolTile({ tool, at }: { tool: Tool; at: number }) {
  const landed = at >= tool.lands;
  return (
    <div className="flex min-w-0 flex-col items-center gap-xxs text-center" data-scene-tool={tool.name} data-scene-tool-landed={landed ? "true" : "false"}>
      <Icon src={tool.icon} lit={litAt(at, tool.lands)} />
      <span className="text-caption text-subtle-foreground">{tool.name}</span>
      <span className={cn("break-keep text-body font-semibold leading-tight", landed ? "wns-fade text-foreground" : "invisible")} data-scene-result={tool.name}>{tool.result}</span>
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

/** One of Hide's four parts, under its name; it lights when a command reaches it. */
function Part({ name, part, lit, children }: { name: string; part: Quadrant; lit: boolean; children: ReactNode }) {
  return (
    <div className={cn("flex min-w-0 flex-col gap-xxs overflow-hidden border-border p-sm [&:nth-child(odd)]:border-r [&:nth-child(-n+2)]:border-b", lit && "wns-fade bg-accent")} data-scene-part={part} data-scene-part-lit={lit ? "true" : "false"}>
      <span className={cn("px-xs text-caption font-semibold", lit ? "text-foreground" : "text-muted-foreground")}>{name}</span>
      {children}
    </div>
  );
}

/** A bot as a tile a viewer knows at a glance: its face large and its name under it; the bot the work goes to stands lit. */
function BotTile({ bot, lit }: { bot: DeskBotFaceOf; lit: boolean }) {
  return (
    <div className={cn("flex min-w-0 flex-col items-center gap-xs rounded-lg p-xs", lit && "bg-accent ring-1 ring-primary")} data-scene-bot={bot.name} data-scene-bot-lit={lit ? "true" : "false"}>
      <BotFace bot={bot} size="large" />
      <span className={cn("truncate text-caption", lit ? "font-semibold text-foreground" : "text-muted-foreground")}>{bot.name}</span>
    </div>
  );
}

/** A row of a part: its state mark, its lead mark and its title. */
function Row({ mark = null, lead, title, added = false }: { mark?: ReactNode; lead: ReactNode; title: string; added?: boolean }) {
  return (
    <div className={cn("flex h-(--size-control) min-w-0 items-center gap-xs rounded-md px-xs text-caption", added && "wns-rise")} data-scene-row={title}>
      {mark ? <span className="flex size-(--size-icon) shrink-0 items-center justify-center">{mark}</span> : null}
      <span className="flex shrink-0 items-center">{lead}</span>
      <span className="truncate">{title}</span>
    </div>
  );
}
