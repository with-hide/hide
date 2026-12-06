// What's new scene for outside connections (1.4.0, operator 2026-12-06): the
// connect dialog's own picture (`ConnectPicture`) drawn large, telling a short
// story in each form under a caption naming it. No Hide screen: the picture's
// frames, its words, and the marks the product draws.
// Act 1, `봇 연결 · 이 봇하고만`: the AI outside Hide hands the 투자 bot work;
// the bot lights up and puts an agent to work under it; the work raises a
// question, which travels back and shows in the AI's box, since a bot
// connection reads the bot's thread and answers its questions (`hide bot read
// --wait` ends at `question`, `hide bot reply` answers the card; approvals
// stay the operator's); the AI's short answer goes back in, on its own line
// under the dimmed question, never over it, and the work goes on.
// Act 2, `전체 연결 · Hide 전체`: the same AI, inside the whole Hide
// (`Hide · 나처럼`), does one thing after another: hands the 투자 bot work,
// starts an agent in `web-app`, starts a mission (through an agent it starts:
// a connection runs no mission command itself, and the mission its agent
// conducts is its work). Each line lights as it comes, with the product's
// at-work mark. No tool's brand or logo; the bot, words and work are
// examples, never the operator's.

import type { ReactNode } from "react";
import { useMemo } from "react";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { LABEL } from "../../settings/DeviceWays";
import "../../settings/deviceWays.css";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the two acts fall inside it. */
export const CONNECTIONS_LOOP_MS = 12_400;
/** Act 1: the work goes to the bot, which lights and starts an agent; a question comes back to the AI; its answer goes in. */
const TELL = 400;
const BOT_LIT = 1_000;
const AGENT = 1_600;
const ASK = 2_500;
const ASKED = 3_100;
const REPLY = 3_800;
const REPLY_SENT = 4_300;
const GOES_ON = 4_900;
/** Act 2: three commands one after another, each lighting what it started. */
const ACT_2 = 6_200;
const COMMANDS = [6_800, 8_000, 9_200] as const;
const TRAVEL = 600;
/** The moment a still picture shows: act 2's end, the bot, the agent and the mission, each the connection's work. */
export const CONNECTIONS_STILL_MS = 11_000;

/** The drawing's own coordinates, as the picture's are; the stage scales it as one image. */
const WIRE = { from: 120, to: 236, y: 98 };
const RUN = WIRE.to - WIRE.from;
/** Act 2's three lines in the whole Hide, by their top. */
const LINE_TOPS = [54, 102, 150] as const;

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
type Message = { words: string; way: "in" | "back"; at: number };

/** What the wire carries, in order: each message's words, its way, and when it sets off. */
function messages(t: Translate, bot: string): Message[] {
  return [
    { words: t("externalTools.dialog.bot.ask"), way: "in", at: TELL },
    { words: t("whatsNewScene.connections.question"), way: "back", at: ASK },
    { words: t("whatsNewScene.connections.answer"), way: "in", at: REPLY_SENT },
    { words: t("whatsNewScene.connections.toBot", { bot }), way: "in", at: COMMANDS[0] },
    { words: t("whatsNewScene.connections.startAgent", { project: "web-app" }), way: "in", at: COMMANDS[1] },
    { words: t("whatsNewScene.connections.startMission"), way: "in", at: COMMANDS[2] },
  ];
}

/** The message on the wire now: the last one that set off, shown until the next, or from the act's start none. */
function onWire(list: Message[], at: number): Message | null {
  const start = at >= ACT_2 ? ACT_2 : 0;
  return list.filter((one) => one.at <= at && one.at >= start).at(-1) ?? null;
}

const CONNECT_CSS = `.wnsc-wire { stroke: var(--muted-foreground); stroke-dasharray: 3 3; }
.wnsc-dot { fill: var(--foreground); }
.wnsc-lit { fill: var(--primary); fill-opacity: 0.16; stroke: var(--primary); }
.wnsc-ring { fill: none; stroke: var(--primary); }
.wnsc-link { stroke: var(--muted-foreground); }
.wnsc-in { animation: wnsc-in ${TRAVEL}ms cubic-bezier(0.4, 0, 0.2, 1) both; }
.wnsc-back { animation: wnsc-back ${TRAVEL}ms cubic-bezier(0.4, 0, 0.2, 1) both; }
.wnsc-light { transform-box: fill-box; transform-origin: center; animation: wnsc-light 0.45s cubic-bezier(0.2, 1, 0.3, 1) both; }
@keyframes wnsc-in { from { transform: translateX(0); } to { transform: translateX(${RUN}px); } }
@keyframes wnsc-back { from { transform: translateX(${RUN}px); } to { transform: translateX(0); } }
@keyframes wnsc-light { from { opacity: 0; transform: scale(0.9); } }
@media (prefers-reduced-motion: reduce) { .wnsc-in, .wnsc-back, .wnsc-light { animation: none; } }`;

export function ConnectionsScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const invest = useMemo<DeskBotFaceOf>(() => ({ default: false, name: t("whatsNewScene.hideBots.invest"), look: { animal: "fox", color: "mustard" }, photo: null }), [t]);
  const list = useMemo(() => messages(t, invest.name), [t, invest.name]);
  const second = at >= ACT_2;
  const wire = onWire(list, at);
  const travelling = wire && at < wire.at + TRAVEL ? wire : null;
  // The AI's box under its name: the bot's question once it arrives, and from the reply its answer on its own line below, the question dimmed; never one on top of the other.
  const asked = !second && at >= ASKED && at < GOES_ON;
  const answered = asked && at >= REPLY;
  return (
    <div className={cn("relative flex flex-col overflow-hidden bg-background p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene="connections" data-scene-act={second ? "full" : "bot"} aria-hidden inert>
      <style>{SCENE_CSS}{CONNECT_CSS}</style>
      <p key={second ? "full" : "bot"} className="wns-fade shrink-0 text-center text-headline text-muted-foreground" data-scene-caption="true">
        <span className="font-semibold text-foreground">{t(second ? "externalTools.mode.full" : "externalTools.mode.bot")}</span>
        {" · "}
        {t(second ? "whatsNewScene.connections.allHide" : "whatsNewScene.connections.onlyBot")}
      </p>
      <svg viewBox="0 0 416 240" className="min-h-0 w-full flex-1" data-scene-picture={second ? "full" : "bot"}>
        {/* The AI outside Hide, the same in both acts; under its name the question it reads, then its answer on the line below. */}
        <g data-scene-ai="true">
          <rect className="dw-frame" x="16" y="62" width="100" height="72" rx="10" strokeWidth="1.3" />
          <text className="dw-name" x="66" y={asked ? 84 : 102.5} textAnchor="middle" fontSize={LABEL * 1.3}>{t("whatsNewScene.connections.ai")}</text>
          {asked ? <text key="question" className={cn("wns-fade", answered ? "dw-label" : "dw-name")} x="66" y="104" textAnchor="middle" fontSize={LABEL * 0.8} data-scene-ai-line="question">{t("whatsNewScene.connections.question")}</text> : null}
          {answered ? <text key="answer" className="dw-name wns-fade" x="66" y="120" textAnchor="middle" fontSize={LABEL * 0.8} data-scene-ai-line="answer">{t("whatsNewScene.connections.answer")}</text> : null}
        </g>
        <text className="dw-label" x="66" y="150" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.outside")}</text>
        {/* The wire, the words it carries, and the dot carrying them. */}
        <line className="wnsc-wire" x1={WIRE.from} y1={WIRE.y} x2={WIRE.to} y2={WIRE.y} strokeWidth="1.2" />
        {wire ? (
          <foreignObject key={`wire-${wire.at}`} x={WIRE.from} y={WIRE.y - 40} width={RUN} height="34" data-scene-wire-words={wire.way}>
            <div className="wns-fade flex size-full items-end justify-center break-keep text-center font-semibold leading-tight text-subtle-foreground" style={{ fontSize: LABEL * 0.9 }}>{wire.words}</div>
          </foreignObject>
        ) : null}
        {travelling ? <circle key={travelling.at} className={cn("wnsc-dot", travelling.way === "in" ? "wnsc-in" : "wnsc-back")} cx={WIRE.from} cy={WIRE.y} r="3.2" data-scene-traveling={travelling.way} /> : null}
        {second ? <AllOfHide at={at} bot={invest} /> : <OneBot at={at} bot={invest} />}
      </svg>
    </div>
  );
}

/** Act 1's right side, the picture's bot side: one bot that lights up and puts an agent to work under it. */
function OneBot({ at, bot }: { at: number; bot: DeskBotFaceOf }) {
  const { t } = useInterfaceTranslation();
  const lit = at >= BOT_LIT;
  return (
    <g data-scene-bot={lit ? "lit" : "still"}>
      <rect className={lit ? "wnsc-lit" : "dw-frame"} x="246" y="70" width="148" height="56" rx="12" strokeWidth="1.3" />
      {lit ? <rect className="wnsc-ring wnsc-light" x="241" y="65" width="158" height="66" rx="15" strokeWidth="1.2" /> : null}
      <Placed x={258} y={82} scale={1.6}><BotFace bot={bot} size="row" /></Placed>
      <text className="dw-name" x="300" y="103" fontSize={LABEL * 1.3}>{bot.name}</text>
      {at >= AGENT ? (
        <g className="wns-fade" data-scene-agent="bot">
          <line className="wnsc-link" x1="320" y1="126" x2="320" y2="148" strokeWidth="1.2" />
          <rect className="wnsc-lit wnsc-light" x="290" y="148" width="60" height="40" rx="10" strokeWidth="1" />
          <Placed x={308} y={156} scale={1.2}><AgentMark kind="claude" /></Placed>
          <AtWork x={336} y={150} />
        </g>
      ) : null}
      <text className="dw-label" x="320" y="210" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.hide")}</text>
    </g>
  );
}

/** Act 2's right side, the picture's full side: the whole Hide, where each command lights what it started, one after another. */
function AllOfHide({ at, bot }: { at: number; bot: DeskBotFaceOf }) {
  const { t } = useInterfaceTranslation();
  const done = COMMANDS.map((start) => at >= start + TRAVEL);
  const [bot0, agent1, mission2] = done;
  const lines: { top: number; mark: ReactNode; words: string; shown: boolean; lit: boolean }[] = [
    { top: LINE_TOPS[0], mark: <BotFace bot={bot} size="row" />, words: bot.name, shown: true, lit: bot0 === true },
    { top: LINE_TOPS[1], mark: <AgentMark kind="codex" />, words: "web-app", shown: agent1 === true, lit: agent1 === true },
    { top: LINE_TOPS[2], mark: <KindIcon kind="mission" />, words: t("whatsNewScene.connections.mission"), shown: mission2 === true, lit: mission2 === true },
  ];
  return (
    <g className="wns-fade" data-scene-all={done.filter(Boolean).length}>
      <rect className="dw-frame" x="240" y="40" width="160" height="160" rx="12" strokeWidth="1.3" />
      {lines.map((line, index) => line.shown ? (
        <g key={index} className={cn(index > 0 && "wns-fade")} data-scene-line={index}>
          <rect className={line.lit ? "wnsc-lit wnsc-light" : "dw-pill"} x="250" y={line.top} width="140" height="40" rx="10" strokeWidth="1" />
          <Placed x={258} y={line.top + 8} scale={1.2}>{line.mark}</Placed>
          <text className="dw-name" x="290" y={line.top + 24} fontSize={LABEL}>{line.words}</text>
          {line.lit ? <AtWork x={374} y={line.top + 2} /> : null}
        </g>
      ) : null)}
      <text className="dw-label" x="320" y="216" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.full.side")}</text>
    </g>
  );
}

/** The product's at-work mark (`StatusMark`, grey and breathing), placed at (x, y) on what is at work. */
function AtWork({ x, y }: { x: number; y: number }) {
  return (
    <foreignObject x={x} y={y} width="12" height="12" data-scene-at-work="true">
      <div className="flex size-full items-center justify-center"><StatusMark mark="going" /></div>
    </foreignObject>
  );
}

/** A screen part placed in the drawing at (x, y), 20 units square before `scale`, as the picture places the bot's face. */
function Placed({ x, y, scale, children }: { x: number; y: number; scale: number; children: ReactNode }) {
  return (
    <g transform={`translate(${x} ${y}) scale(${scale})`}>
      <foreignObject width="20" height="20">
        <div className="flex size-full items-center justify-center">{children}</div>
      </foreignObject>
    </g>
  );
}
