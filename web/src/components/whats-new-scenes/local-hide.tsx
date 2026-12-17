// What's new scene for calling Hide from other AI tools, in two sides. Left, this computer: four AI tools (Claude, the
// Codex app, Orca, Herdr) each reach Hide as a whole, its bots, agents and missions, with no connection, since a tool
// outside Hide's panes runs `hide` directly as the operator (`hide guide bots`); Claude hands the 투자 bot work, and
// the bot's row says where it came from as its post does (`AuthorName`: `나 · Claude에서`). Right, outside: AI
// assistants joined to the 투자 bot alone through a bot connection (`봇 연결 · 이 봇하고만`), Pickle at work and Muse
// and Claude Duet muted, as the connections scene draws them; Pickle hands the bot work, and the row adds the
// connection's name. The tools' marks: Claude's and Codex's as Hide bundles them (`agentLogo`), Orca's app icon and
// Herdr's logo as their repositories publish them, and the assistants' App Store icons, the same files the connections
// scene uses, all copied small beside this file. The bot and the words are examples, never the operator's.

import type { ReactNode } from "react";
import { useMemo } from "react";
import { agentLogo } from "../../agentLogos";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { LABEL } from "../../settings/DeviceWays";
import "../../settings/deviceWays.css";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { AuthorName } from "../desk/post-author";
import { StatusMark } from "../status-mark";
import claudeDuetIcon from "./claude-duet.png";
import herdrIcon from "./herdr.svg";
import museIcon from "./muse.png";
import orcaIcon from "./orca.png";
import pickleIcon from "./pickle.png";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: Claude's work reaches the bot, then Pickle's. */
export const LOCAL_HIDE_LOOP_MS = 7_000;
/** Claude's tile lights and its words set off along its line into Hide. */
const LOCAL_SENT = 300;
/** They arrive: Hide lights as a whole, and the 투자 bot takes the work under Claude's name. */
const LOCAL_IN = 900;
/** Pickle's words set off along the bot connection, into the 투자 bot alone. */
const OUTSIDE_SENT = 2_800;
const OUTSIDE_IN = 3_400;
/** How long words take along a line. */
const TRAVEL = 600;
/** The moment a still picture shows: both posts in the bot's row, Claude's tile and Pickle lit. */
export const LOCAL_HIDE_STILL_MS = 5_200;

/** The drawing's own coordinates; the stage scales it as one picture. */
const VIEW = { w: 480, h: 350 };
/** Hide in the middle, the bot's row inside it, and the two lines that reach them. */
const HIDE = { x: 170, y: 70, w: 140, h: 250 };
const BOT = { x: 180, y: 116, w: 120, h: 84 };
const LOCAL_LINE = { from: 100, to: HIDE.x };
const OUTSIDE_LINE = { from: BOT.x + BOT.w, to: 372, y: BOT.y + 22 };
/** The tools down the left, each on its own line into Hide. */
const TOOL_Y = [80, 146, 212, 278];

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
type Tool = { name: string; icon: string | null };

/** The scene's tools, assistants, bot and words, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const tools: Tool[] = [
    { name: "Claude", icon: agentLogo("claude") },
    { name: "Codex", icon: agentLogo("codex") },
    { name: "Orca", icon: orcaIcon },
    { name: "Herdr", icon: herdrIcon },
  ];
  const invest: DeskBotFaceOf = { default: false, name: t("whatsNewScene.hideBots.invest"), look: { animal: "fox", color: "mustard" }, photo: null };
  // Muse and Claude Duet read the same in every language; Pickle reads 피클 in Korean.
  const pickle = t("whatsNewScene.localHide.pickle");
  return { tools, invest, pickle, others: [{ name: "Muse", icon: museIcon }, { name: "Claude Duet", icon: claudeDuetIcon }], localWords: t("whatsNewScene.localHide.ask"), outsideWords: t("externalTools.dialog.bot.ask") };
}

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= OUTSIDE_IN) return "outside-in";
  if (at >= OUTSIDE_SENT) return "outside-sent";
  if (at >= LOCAL_IN) return "local-in";
  if (at >= LOCAL_SENT) return "local-sent";
  return "still";
}

const LOCAL_CSS = `.wnsl-line { stroke: var(--muted-foreground); }
.wnsl-wire { stroke: var(--muted-foreground); stroke-dasharray: 3 3; }
.wnsl-used { stroke: var(--primary); }
.wnsl-dot { fill: var(--foreground); }
.wnsl-lit { fill: var(--primary); fill-opacity: 0.16; stroke: var(--primary); }
.wnsl-ring { fill: none; stroke: var(--primary); }
.wnsl-in { animation: wnsl-in ${TRAVEL}ms cubic-bezier(0.4, 0, 0.2, 1) both; }
.wnsl-back { animation: wnsl-back ${TRAVEL}ms cubic-bezier(0.4, 0, 0.2, 1) both; }
.wnsl-light { transform-box: fill-box; transform-origin: center; animation: wnsl-light 0.45s cubic-bezier(0.2, 1, 0.3, 1) both; }
@keyframes wnsl-in { from { transform: translateX(0); } to { transform: translateX(${LOCAL_LINE.to - LOCAL_LINE.from}px); } }
@keyframes wnsl-back { from { transform: translateX(${OUTSIDE_LINE.to - OUTSIDE_LINE.from}px); } to { transform: translateX(0); } }
@keyframes wnsl-light { from { opacity: 0; transform: scale(0.9); } }
@media (prefers-reduced-motion: reduce) { .wnsl-in, .wnsl-back, .wnsl-light { animation: none; } }`;

export function LocalHideScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const localIn = at >= LOCAL_IN;
  const outsideIn = at >= OUTSIDE_IN;
  const centre = HIDE.x + HIDE.w / 2;
  return (
    <div className={cn("relative flex flex-col overflow-hidden bg-background p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene="local-hide" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}{LOCAL_CSS}</style>
      <svg viewBox={`0 0 ${VIEW.w} ${VIEW.h}`} className="min-h-0 w-full flex-1" data-scene-picture="local-hide">
        {/* The two sides' names: this computer, with no connection and all of Hide; outside, a bot connection to one bot. */}
        <Side x={14} name={t("whatsNewScene.localHide.thisComputer")} note={t("whatsNewScene.localHide.whole")} side="local" />
        <Side x={VIEW.w - 6} name={t("externalTools.dialog.outside")} note={`${t("externalTools.mode.bot")} · ${t("whatsNewScene.connections.onlyBot")}`} side="outside" />

        {/* Hide as a whole: its bots, the 투자 bot's row among them, its agents and its missions. */}
        <g data-scene-hide={localIn ? "lit" : "still"}>
          <rect className="dw-frame" x={HIDE.x} y={HIDE.y} width={HIDE.w} height={HIDE.h} rx="12" strokeWidth="1.3" />
          {localIn && !outsideIn ? <rect key="whole" className="wnsl-ring wnsl-light" x={HIDE.x - 4} y={HIDE.y - 4} width={HIDE.w + 8} height={HIDE.h + 8} rx="15" strokeWidth="1.2" /> : null}
          <text className="dw-name" x={centre} y={HIDE.y + 20} textAnchor="middle" fontSize={LABEL * 1.3}>{t("externalTools.dialog.hide")}</text>
          <text className="dw-label" x={BOT.x} y={BOT.y - 6} fontSize={LABEL * 0.8}>{t("whatsNewScene.localHide.bots")}</text>
          <BotRow at={at} bot={told.invest} pickle={told.pickle} />
          <Part y={226} name={t("whatsNewScene.localHide.agents")} />
          <Part y={270} name={t("whatsNewScene.localHide.missions")} />
        </g>

        {/* This computer: each tool on its own line into Hide; Claude's carries its words. */}
        {told.tools.map((tool, index) => {
          const y = TOOL_Y[index]!;
          const sending = index === 0 && at >= LOCAL_SENT;
          return (
            <g key={tool.name} data-scene-tool={tool.name} data-scene-tool-lit={sending ? "true" : "false"}>
              <Placed x={14} y={y} scale={1.2}><AppIcon src={tool.icon} /></Placed>
              {sending ? <rect className="wnsl-ring wnsl-light" x="11" y={y - 3} width="30" height="30" rx="8" strokeWidth="1.2" /> : null}
              <text className={sending ? "dw-name" : "dw-label"} x="46" y={y + 16} fontSize={LABEL}>{tool.name}</text>
              <line className={sending && localIn ? "wnsl-used" : "wnsl-line"} x1={LOCAL_LINE.from} y1={y + 12} x2={LOCAL_LINE.to} y2={y + 12} strokeWidth="1.2" />
            </g>
          );
        })}
        {at >= LOCAL_SENT ? <Words x={LOCAL_LINE.from} y={TOOL_Y[0]! - 24} width={LOCAL_LINE.to - LOCAL_LINE.from} words={told.localWords} side="local" /> : null}
        {at >= LOCAL_SENT && at < LOCAL_SENT + TRAVEL ? <circle className="wnsl-dot wnsl-in" cx={LOCAL_LINE.from} cy={TOOL_Y[0]! + 12} r="3.2" data-scene-traveling="local" /> : null}

        {/* Outside: Pickle on a bot connection into the 투자 bot alone; Muse and Claude Duet muted below it. */}
        <line className="wnsl-wire" x1={OUTSIDE_LINE.from} y1={OUTSIDE_LINE.y} x2={OUTSIDE_LINE.to} y2={OUTSIDE_LINE.y} strokeWidth="1.2" />
        {at >= OUTSIDE_SENT ? <Words x={OUTSIDE_LINE.from} y={OUTSIDE_LINE.y - 30} width={OUTSIDE_LINE.to - OUTSIDE_LINE.from} words={told.outsideWords} side="outside" /> : null}
        {at >= OUTSIDE_SENT && at < OUTSIDE_SENT + TRAVEL ? <circle className="wnsl-dot wnsl-back" cx={OUTSIDE_LINE.from} cy={OUTSIDE_LINE.y} r="3.2" data-scene-traveling="outside" /> : null}
        <g data-scene-assistant="pickle" data-scene-assistant-lit={at >= OUTSIDE_SENT ? "true" : "false"}>
          <rect className={at >= OUTSIDE_SENT ? "wnsl-lit" : "dw-frame"} x={OUTSIDE_LINE.to} y={OUTSIDE_LINE.y - 22} width="96" height="44" rx="10" strokeWidth="1.3" />
          <Placed x={OUTSIDE_LINE.to + 8} y={OUTSIDE_LINE.y - 11} scale={1.1}><AppIcon src={pickleIcon} /></Placed>
          <text className="dw-name" x={OUTSIDE_LINE.to + 36} y={OUTSIDE_LINE.y + 4} fontSize={LABEL * 1.1}>{told.pickle}</text>
          {at >= OUTSIDE_SENT ? <AtWork x={OUTSIDE_LINE.to + 80} y={OUTSIDE_LINE.y - 18} /> : null}
        </g>
        {told.others.map((other, index) => (
          <g key={other.name} className="opacity-(--opacity-dimmed)" data-scene-assistant={other.name}>
            <Placed x={OUTSIDE_LINE.to + 8} y={OUTSIDE_LINE.y + 44 + index * 40} scale={1}><AppIcon src={other.icon} /></Placed>
            <text className="dw-label" x={OUTSIDE_LINE.to + 34} y={OUTSIDE_LINE.y + 58 + index * 40} fontSize={LABEL}>{other.name}</text>
          </g>
        ))}
      </svg>
    </div>
  );
}

/** A side's name over it, and under it how it reaches Hide, held to the picture's outer edge. */
function Side({ x, name, note, side }: { x: number; name: string; note: string; side: "local" | "outside" }) {
  const anchor = side === "local" ? "start" : "end";
  return (
    <g data-scene-side={side}>
      <text className="dw-name" x={x} y="26" textAnchor={anchor} fontSize={LABEL * 1.1}>{name}</text>
      <text className="dw-label" x={x} y="42" textAnchor={anchor} fontSize={LABEL * 0.8} data-scene-side-note={side}>{note}</text>
    </g>
  );
}

/** The 투자 bot's row in Hide: its face and name, lit once work comes, and under it who each post came from, as its post says. */
function BotRow({ at, bot, pickle }: { at: number; bot: DeskBotFaceOf; pickle: string }) {
  const lit = at >= LOCAL_IN;
  const from = [
    ...(at >= LOCAL_IN ? [{ key: "local", author: { kind: "operator" as const, from: "Claude" } }] : []),
    ...(at >= OUTSIDE_IN ? [{ key: "outside", author: { kind: "connection" as const, id: "pickle", name: pickle } }] : []),
  ];
  return (
    <g data-scene-bot={lit ? "lit" : "still"}>
      <rect className={lit ? "wnsl-lit" : "dw-frame"} x={BOT.x} y={BOT.y} width={BOT.w} height={BOT.h} rx="10" strokeWidth="1.2" />
      <Placed x={BOT.x + 8} y={BOT.y + 6} scale={1.1}><BotFace bot={bot} size="row" /></Placed>
      <text className="dw-name" x={BOT.x + 36} y={BOT.y + 21} fontSize={LABEL * 1.1}>{bot.name}</text>
      {lit ? <AtWork x={BOT.x + BOT.w - 18} y={BOT.y + 8} /> : null}
      <foreignObject x={BOT.x + 8} y={BOT.y + 32} width={BOT.w - 14} height={BOT.h - 34}>
        <div className="flex size-full flex-col gap-xxs leading-tight" style={{ fontSize: LABEL * 0.8 }}>
          {from.map((one) => <div key={one.key} className="wns-fade flex min-w-0 font-semibold text-foreground" data-scene-from={one.key}><AuthorName author={one.author} chip={false} /></div>)}
        </div>
      </foreignObject>
    </g>
  );
}

/** One of Hide's other parts, standing for the rest of it. */
function Part({ y, name }: { y: number; name: string }) {
  return (
    <g data-scene-part={name}>
      <rect className="dw-frame" x={BOT.x} y={y} width={BOT.w} height="26" rx="8" strokeWidth="1" strokeOpacity="0.6" />
      <text className="dw-label" x={BOT.x + 10} y={y + 17} fontSize={LABEL * 0.9}>{name}</text>
    </g>
  );
}

/** Words travelling along a line, set over it. */
function Words({ x, y, width, words, side }: { x: number; y: number; width: number; words: string; side: "local" | "outside" }) {
  return (
    <foreignObject x={x} y={y} width={width} height="26" data-scene-words={side}>
      <div className="wns-fade flex size-full items-end justify-center break-keep text-center font-semibold leading-tight text-subtle-foreground" style={{ fontSize: LABEL * 0.8 }}>{words}</div>
    </foreignObject>
  );
}

/** The product's at-work mark (`StatusMark`, grey and breathing), placed at (x, y). */
function AtWork({ x, y }: { x: number; y: number }) {
  return (
    <foreignObject x={x} y={y} width="12" height="12" data-scene-at-work="true">
      <div className="flex size-full items-center justify-center"><StatusMark mark="going" /></div>
    </foreignObject>
  );
}

/** An app's icon, rounded as the bot's face is (`BotFace` at `row`). */
function AppIcon({ src }: { src: string | null }) {
  return src ? <img src={src} alt="" className="size-(--size-icon-lg) rounded-sm" draggable={false} /> : null;
}

/** A screen part placed in the drawing at (x, y), 20 units square before `scale`. */
function Placed({ x, y, scale, children }: { x: number; y: number; scale: number; children: ReactNode }) {
  return (
    <g transform={`translate(${x} ${y}) scale(${scale})`}>
      <foreignObject width="20" height="20">
        <div className="flex size-full items-center justify-center">{children}</div>
      </foreignObject>
    </g>
  );
}
