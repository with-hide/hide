// What's new scene for calling Hide from the other AI tools on this computer: outside Hide's panes, a tool runs `hide`
// directly as the operator, with no connection and no approval, and `hide bot send <bot> --from <name>` hands one of
// its bots work under the tool's name (`hide guide bots`). Four tools stand over Hide's window as app tiles, Claude, the
// Codex app, Orca and Herdr. Claude hands the 투자 bot work: its tile lights and the words it sends show under the
// tiles; the thread joins `개요 › 외부 대화` under `Claude`, never the bot's own conversation; the pointer opens it, and
// the thread heads with the post under `나`, the tool's name muted beside it (`AuthorName`), and the bot answers there
// and works on it. Then Orca hands it work the same way, its place moving to the top of the list as the newest.
// Drawn from the room's own parts and words (`DeskChatHead`, `ThreadHead`, `SceneTalk`, `GlancePageFrame`,
// `GlanceGroup`, `ThreadRowView`); the tiles are the scene's own, each tool's own mark: Claude's and Codex's as Hide
// bundles them (`agentLogo`), Orca's app icon and Herdr's logo as their repositories publish them, copied small beside
// this file. The bot, the posts and the work are examples, never the operator's.

import { useMemo, useRef } from "react";
import { agentProductName } from "../../agentAdapters";
import { agentLogo } from "../../agentLogos";
import { nowParts } from "../../deskNow";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot, DeskThreadRow } from "../../snapshot";
import { rowWords } from "../../talkLines";
import { ThreadHead } from "../desk/desk-thread-panel";
import { DeskChatHead } from "../desk/desk-room";
import { GlanceGroup, GlancePageFrame } from "../desk/glance-panel";
import { ThreadMark } from "../desk/thread-mark";
import { ThreadRowView } from "../desk/thread-row";
import { sceneAnswer, SceneTalk, sceneThread, sceneSaid } from "./bot-talk";
import herdrMark from "./herdr.svg";
import orcaMark from "./orca.png";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const LOCAL_HIDE_LOOP_MS = 11_000;
/** Claude's tile lights and its words come in a letter at a time, then are sent; its thread joins 외부 대화 under Claude. */
const FIRST_TYPE = 300;
const FIRST_TYPED = 1_500;
const FIRST_SENT = 1_900;
/** The pointer goes to the new row and opens the thread. */
const POINT = 2_300;
const PRESS = 2_900;
const OPENED = 3_000;
/** The bot answers in the thread and works on it, then is done. */
const ANSWERED = 3_800;
const DONE = 5_000;
/** Orca hands the bot work the same way; its thread comes in at the top. */
const SECOND_TYPE = 5_400;
const SECOND_TYPED = 6_600;
const SECOND_SENT = 7_000;
/** The moment a still picture shows: both sent, Claude's thread answered and open, Orca's at work. */
export const LOCAL_HIDE_STILL_MS = 9_000;

const MINUTE = 60_000;
const INVEST_ID = "invest";
const FIRST_THREAD = 21;
const SECOND_THREAD = 22;
const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
/** An AI tool on this computer, as its tile draws it: its name and its own mark. */
type Tool = { name: string; mark: string | null };
type Sender = Tool & {
  body: string; title: string; thread: number; type: number; typed: number; sent: number;
  /** When it posted, on the reader's own clock. */ at_ms: number;
  /** What its thread's line says while the bot works on it. */ working: string;
};

/** The scene's tools, bot and posts, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  // Claude posts two minutes before the reader's now and Orca at it, so the times read the same in any still picture.
  const now = Date.now();
  const invest: DeskBot = {
    id: INVEST_ID, name: t("whatsNewScene.hideBots.invest"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const claude: Tool = { name: "Claude", mark: agentLogo("claude") };
  const codex: Tool = { name: "Codex", mark: agentLogo("codex") };
  const orca: Tool = { name: "Orca", mark: orcaMark };
  const herdr: Tool = { name: "Herdr", mark: herdrMark };
  const first: Sender = { ...claude, body: t("whatsNewScene.hideBots.post"), title: t("whatsNewScene.hideBots.session"), thread: FIRST_THREAD, type: FIRST_TYPE, typed: FIRST_TYPED, sent: FIRST_SENT, at_ms: now - 2 * MINUTE, working: t("whatsNewScene.hideBots.reading") };
  const second: Sender = { ...orca, body: t("whatsNewScene.localHide.briefPost"), title: t("whatsNewScene.localHide.briefTitle"), thread: SECOND_THREAD, type: SECOND_TYPE, typed: SECOND_TYPED, sent: SECOND_SENT, at_ms: now, working: t("whatsNewScene.localHide.briefWorking") };
  return {
    now, invest, tools: [claude, codex, orca, herdr], first, second,
    oldPost: t("whatsNewScene.hideBots.oldPost"), oldReply: t("whatsNewScene.hideBots.oldReply"),
    started: t("whatsNewScene.localHide.started"), done: t("whatsNewScene.localHide.done"),
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= SECOND_SENT) return "second-sent";
  if (at >= SECOND_TYPE) return "second-sending";
  if (at >= DONE) return "done";
  if (at >= ANSWERED) return "answered";
  if (at >= OPENED) return "opened";
  if (at >= FIRST_SENT) return "first-sent";
  if (at >= FIRST_TYPE) return "first-sending";
  return "still";
}

/** The tool handing work over at `at`, from its first letter until the next one starts: none before the first. */
function sending(told: Story, at: number): Sender | null {
  return [told.second, told.first].find((one) => at >= one.type) ?? null;
}

/** The thread a tool's post opened, as its row and line read it at `at`: at work, then answered. */
function threadOf(sender: Sender, at: number, told: Story): DeskThreadRow {
  const part: Partial<DeskThreadRow> = { opener: { kind: "operator", from: sender.name }, origin: undefined, source: "program", sessions: 1 };
  const done = sender === told.first && at >= DONE;
  return sceneThread(sender.thread, INVEST_ID, sender.title, sender.at_ms, 1, done
    ? { ...part, mark: "done", unread: true, replies: 2, preview: { kind: "text", text: told.done } }
    : { ...part, state: "thinking", mark: "going", working_line: sender.working });
}

export function LocalHideScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const opened = at >= OPENED;
  const point = usePointerAt(scene, at >= POINT ? `[data-desk-thread-row="${FIRST_THREAD}"]` : null, { left: 70, top: 70 }, at);
  const now = sending(told, at);
  // The places the bot's talk from outside came from, the one that moved last first.
  const places = [told.second, told.first].filter((one) => at >= one.sent);
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="local-hide" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {/* The AI tools on this computer, outside Hide: each runs `hide` itself. */}
      <div className="flex shrink-0 flex-col items-center gap-md px-lg pt-lg pb-md" data-scene-tools="true">
        <div className="flex items-start justify-center gap-xxl">
          {told.tools.map((tool) => <ToolTile key={tool.name} tool={tool} lit={now?.name === tool.name} />)}
        </div>
        <Handing sender={now} bot={told.invest.name} at={at} />
      </div>
      {/* Hide's window: the bot's room, its talk at the left and 개요 › 외부 대화 at the right. */}
      <div className="flex min-h-0 flex-1 border-t border-border" data-scene-room={INVEST_ID}>
        <div className="flex min-w-0 flex-1 flex-col" data-scene-open={opened ? FIRST_THREAD : "conversation"}>
          {opened ? <FirstThread at={at} told={told} /> : <Conversation told={told} />}
        </div>
        <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-outside={places.map((one) => one.name).join(",")}>
          <GlancePageFrame title={t("ask.overview.titleNone")} onBack={noop} onFold={noop}>
            <>
              {places.length === 0 ? <p className="text-body text-muted-foreground">{t("externalTools.overview.empty")}</p> : null}
              {places.map((one) => <Place key={one.name} sender={one} at={at} told={told} />)}
            </>
          </GlancePageFrame>
        </div>
      </div>
      <ScenePointer {...point} shown={at >= POINT && at < OPENED + 600} pressed={at >= PRESS && at < PRESS + 250} />
    </div>
  );
}

/** A tool as an app tile: its own mark on the logo plate, its name under it; lit while it hands the bot work. */
function ToolTile({ tool, lit }: { tool: Tool; lit: boolean }) {
  return (
    <div className="flex flex-col items-center gap-xs" data-scene-tool={tool.name} data-scene-tool-lit={lit ? "true" : "false"}>
      <span key={lit ? "lit" : "still"} className={cn("flex size-(--size-touch-target) items-center justify-center overflow-hidden rounded-lg bg-(--logo-plate) shadow-raised", lit && "wns-pop ring-2 ring-primary")}>
        {tool.mark ? <img src={tool.mark} alt="" className="size-full object-contain" /> : null}
      </span>
      <span className={cn("text-caption", lit ? "font-semibold text-foreground" : "text-muted-foreground")}>{tool.name}</span>
    </div>
  );
}

/** What the lit tool hands the bot: the command it runs, cut short, and its words a letter at a time; kept until the next tool starts. */
function Handing({ sender, bot, at }: { sender: Sender | null; bot: string; at: number }) {
  const letters = Array.from(sender?.body ?? "");
  const shown = sender ? letters.slice(0, Math.round(letters.length * Math.min(1, (at - sender.type) / (sender.typed - sender.type)))).join("") : "";
  return (
    <div className="flex min-h-[2lh] w-full max-w-(--size-editor-measure) flex-col items-center gap-xxs text-center" data-scene-handing={sender?.name ?? "none"}>
      {sender ? (
        <>
          <span key={sender.name} className="wns-fade font-mono text-caption text-muted-foreground" data-scene-command={sender.name}>{`hide bot send ${bot} --from ${sender.name} …`}</span>
          <span className="text-body text-foreground" data-scene-words={sender.name}>{`“${shown}”`}</span>
        </>
      ) : null}
    </div>
  );
}

/** The bot's own conversation before a thread is opened: what the operator said there, untouched by the tools' posts. */
function Conversation({ told }: { told: Story }) {
  // Earlier the same day, so its times read before the tools'.
  const earlier = told.now - 40 * MINUTE;
  return (
    <>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
        <DeskChatHead bot={told.invest} now={nowParts({ asking: 0, reads: 0, active: 0 })} />
      </div>
      <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden">
        <SceneTalk bot={told.invest} items={[sceneSaid(1, told.oldPost, earlier), sceneAnswer(2, "claude", told.oldReply, earlier + MINUTE)]} threads={[]} />
      </div>
    </>
  );
}

/** Claude's thread, opened: its post under `나 · Claude에서`, then the bot's answers, at work until it is done. */
function FirstThread({ at, told }: { at: number; told: Story }) {
  const posted = told.first.at_ms;
  const replies = [
    ...(at >= ANSWERED ? [sceneAnswer(2, "claude", told.started, posted + MINUTE)] : []),
    ...(at >= DONE ? [sceneAnswer(3, "claude", told.done, posted + 2 * MINUTE)] : []),
  ];
  const first = { item: 1, text: told.first.body, mentions: [], attachments: [], at_ms: posted, replies: replies.length, author: { kind: "operator" as const, from: told.first.name } };
  return (
    <>
      <ThreadHead thread={FIRST_THREAD} title={told.first.title} workspace={null} files={null} onClose={noop} panel={null} chips={null} />
      <div className="flex min-h-0 flex-1 flex-col justify-start overflow-hidden pt-sm" data-scene-thread={FIRST_THREAD}>
        <SceneTalk bot={told.invest} first={first} items={replies} threads={[]} working={at < DONE ? { phase: "thinking", since: null } : null} />
      </div>
    </>
  );
}

/** One tool's place in 외부 대화: its name and how many threads came, over their rows. */
function Place({ sender, at, told }: { sender: Sender; at: number; told: Story }) {
  const { t } = useInterfaceTranslation();
  const row = threadOf(sender, at, told);
  const words = rowWords(row, { live: null, ask: null, resting: null, mission: null, agent: agentProductName(row.agent) ?? "", jobs: {} }, t);
  return (
    <GlanceGroup name={sender.name} end={<span className="shrink-0 tabular-nums">1</span>} label={sender.name} data-scene-place={sender.name}>
      <div className="wns-rise">
        <ThreadRowView number={row.number} title={row.title} mark={<ThreadMark row={row} />} words={words} row={row} onOpen={noop} />
      </div>
    </GlanceGroup>
  );
}

const noop = () => undefined;
