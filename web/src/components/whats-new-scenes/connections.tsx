// `봇 연결 · 이 봇하고만`: AI assistants outside Hide (Pickle, Muse, Claude
// Duet, each with its own app icon) stand on the outside side, and Pickle hands
// the 투자 bot work; the bot lights up and puts an agent to work under it; the
// work raises a question, which travels back and shows in Pickle's box, since a bot
// connection reads the bot's thread and answers its questions (`hide bot read
// --wait` ends at `question`, `hide bot reply` answers the card; approvals
// stay the operator's); the AI's short answer goes back in, on its own line
// under the dimmed question, never over it, and the work goes on.
import type { ReactNode } from "react";
import { useMemo } from "react";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { LABEL } from "../../settings/DeviceWays";
import "../../settings/deviceWays.css";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { StatusMark } from "../status-mark";
import claudeDuetIcon from "./claude-duet.png";
import museIcon from "./muse.png";
import pickleIcon from "./pickle.png";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: from handing over work to answering. */
export const CONNECTIONS_LOOP_MS = 6_200;
/** The work goes to the bot, which lights and starts an agent; a question comes back to the AI; its answer goes in. */
const TELL = 400;
const BOT_LIT = 1_000;
const AGENT = 1_600;
const ASK = 2_500;
const ASKED = 3_100;
const REPLY = 3_800;
const REPLY_SENT = 4_300;
const GOES_ON = 4_900;
const TRAVEL = 600;
export const CONNECTIONS_STILL_MS = 4_500;

/** The drawing's own coordinates, as the picture's are; the stage scales it as one image. */
const WIRE = { from: 120, to: 236, y: 98 };
const RUN = WIRE.to - WIRE.from;
type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
/**
 * The outside assistants the bot connection works with, each its App Store icon at 128 px (retrieved 2026-12-18:
 * Pickle, Inc.'s 피클, Meta's Muse, Anthropic's Claude Duet), named as each product names itself: Pickle's name is
 * a word of the catalog, since it reads 피클 in Korean; Muse and Claude Duet read the same in every language.
 */
const OTHERS = [
  { id: "muse", name: "Muse", icon: museIcon, y: 34 },
  { id: "claude-duet", name: "Claude Duet", icon: claudeDuetIcon, y: 142 },
] as const;
type Message = { words: string; way: "in" | "back"; at: number };

/** What the wire carries, in order: each message's words, its way, and when it sets off. */
function messages(t: Translate): Message[] {
  return [
    { words: t("externalTools.dialog.bot.ask"), way: "in", at: TELL },
    { words: t("whatsNewScene.connections.question"), way: "back", at: ASK },
    { words: t("whatsNewScene.connections.answer"), way: "in", at: REPLY_SENT },
  ];
}

/** The message on the wire now: the last one that set off, shown until the next, or none before the first message. */
function onWire(list: Message[], at: number): Message | null {
  return list.filter((one) => one.at <= at).at(-1) ?? null;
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

export function ConnectionsScene({ at, name = "connections" }: SceneProps & { name?: "bots" | "connections" }) {
  const { t } = useInterfaceTranslation();
  const invest = useMemo<DeskBotFaceOf>(() => ({ default: false, name: t("whatsNewScene.hideBots.invest"), look: { animal: "fox", color: "mustard" }, photo: null }), [t]);
  const list = useMemo(() => messages(t), [t]);
  const wire = onWire(list, at);
  const travelling = wire && at < wire.at + TRAVEL ? wire : null;
  // Pickle's box under its icon and name: the bot's question once it arrives, and from the reply its answer on its own line below, the question dimmed; never one on top of the other.
  const asked = at >= ASKED && at < GOES_ON;
  const answered = asked && at >= REPLY;
  return (
    <div className={cn("relative flex flex-col overflow-hidden bg-background p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene={name} data-scene-act="bot" aria-hidden inert>
      <style>{SCENE_CSS}{CONNECT_CSS}</style>
      <p className="wns-fade shrink-0 text-center text-headline text-muted-foreground" data-scene-caption="true">
        <span className="font-semibold text-foreground">{t("externalTools.mode.bot")}</span>
        {" · "}
        {t("whatsNewScene.connections.onlyBot")}
      </p>
      <svg viewBox="0 0 416 240" className="min-h-0 w-full flex-1" data-scene-picture="bot">
        {/* The assistants outside Hide: Pickle, wired to the bot, in its box, with under its name the question it reads, then its answer on the line below; Muse above it and Claude Duet below. */}
        {OTHERS.map((other) => (
          <g key={other.id} data-scene-assistant={other.id}>
            <Placed x={25} y={other.y} scale={1}><AppIcon src={other.icon} /></Placed>
            <text className="dw-label" x="52" y={other.y + 14} fontSize={LABEL}>{other.name}</text>
          </g>
        ))}
        <g data-scene-assistant="pickle" data-scene-ai="true">
          <rect className="dw-frame" x="16" y="62" width="100" height="72" rx="10" strokeWidth="1.3" />
          <Placed x={24} y={asked ? 69 : 87} scale={1.1}><AppIcon src={pickleIcon} /></Placed>
          <text className="dw-name" x="52" y={asked ? 84.5 : 102.5} fontSize={LABEL * 1.3}>{t("whatsNewScene.connections.pickle")}</text>
          {asked ? <text key="question" className={cn("wns-fade", answered ? "dw-label" : "dw-name")} x="66" y="104" textAnchor="middle" fontSize={LABEL * 0.8} data-scene-ai-line="question">{t("whatsNewScene.connections.question")}</text> : null}
          {answered ? <text key="answer" className="dw-name wns-fade" x="66" y="120" textAnchor="middle" fontSize={LABEL * 0.8} data-scene-ai-line="answer">{t("whatsNewScene.connections.answer")}</text> : null}
        </g>
        <text className="dw-label" x="66" y="210" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.outside")}</text>
        {/* The wire, the words it carries, and the dot carrying them. */}
        <line className="wnsc-wire" x1={WIRE.from} y1={WIRE.y} x2={WIRE.to} y2={WIRE.y} strokeWidth="1.2" />
        {wire ? (
          <foreignObject key={`wire-${wire.at}`} x={WIRE.from} y={WIRE.y - 40} width={RUN} height="34" data-scene-wire-words={wire.way}>
            <div className="wns-fade flex size-full items-end justify-center break-keep text-center font-semibold leading-tight text-subtle-foreground" style={{ fontSize: LABEL * 0.9 }}>{wire.words}</div>
          </foreignObject>
        ) : null}
        {travelling ? <circle key={travelling.at} className={cn("wnsc-dot", travelling.way === "in" ? "wnsc-in" : "wnsc-back")} cx={WIRE.from} cy={WIRE.y} r="3.2" data-scene-traveling={travelling.way} /> : null}
        <OneBot at={at} bot={invest} />
      </svg>
    </div>
  );
}

/** One bot that lights up and puts an agent to work under it. */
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

/** The product's at-work mark (`StatusMark`, grey and breathing), placed at (x, y) on what is at work. */
function AtWork({ x, y }: { x: number; y: number }) {
  return (
    <foreignObject x={x} y={y} width="12" height="12" data-scene-at-work="true">
      <div className="flex size-full items-center justify-center"><StatusMark mark="going" /></div>
    </foreignObject>
  );
}

/** An outside assistant's app icon, rounded as the bot's face is (`BotFace` at `row`). */
function AppIcon({ src }: { src: string }) {
  return <img src={src} alt="" className="size-(--size-icon-lg) rounded-sm" draggable={false} />;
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
