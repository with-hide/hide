// What's new scene for calling Hide from a program on this computer: outside Hide's panes, a program runs `hide`
// directly as the operator, with no connection and no approval, and `hide bot send <bot> --from <name>` hands one of
// its bots work under the program's name (`hide guide bots`). Two programs stand over Hide's window, a Codex terminal
// and the Claude app, each running the command. Codex's post opens a thread that joins `개요 › 외부 대화` under
// `Codex`, never the bot's own conversation; the pointer opens it, and the thread heads with the post under `나`, its
// program's name muted beside it (`AuthorName`), and the bot answers there and works on it. Then Claude's post comes
// in the same way, its place moving to the top of the list as the newest. Drawn from the room's own parts and words
// (`DeskChatHead`, `ThreadHead`, `SceneTalk`, `GlancePageFrame`, `GlanceGroup`, `ThreadRowView`); the programs'
// windows are the scene's own, a frame with the program's mark and name around the command it runs. The bot, the posts
// and the work are examples, never the operator's.

import { useMemo, useRef } from "react";
import { AgentMark } from "../../AgentMark";
import { agentProductName } from "../../agentAdapters";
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
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const LOCAL_HIDE_LOOP_MS = 11_000;
/** Codex's terminal types the command and runs it; its thread joins 외부 대화 under Codex. */
const CODEX_TYPE = 300;
const CODEX_TYPED = 1_700;
const CODEX_SENT = 1_900;
/** The pointer goes to the new row and opens the thread. */
const POINT = 2_300;
const PRESS = 2_900;
const OPENED = 3_000;
/** The bot answers in the thread and works on it, then is done. */
const ANSWERED = 3_800;
const DONE = 5_000;
/** The Claude app runs the same command under its own name; its thread comes in at the top. */
const CLAUDE_TYPE = 5_400;
const CLAUDE_TYPED = 6_800;
const CLAUDE_SENT = 7_000;
/** The moment a still picture shows: both commands run, Codex's thread answered and open, Claude's at work. */
export const LOCAL_HIDE_STILL_MS = 9_000;

const MINUTE = 60_000;
const INVEST_ID = "invest";
const CODEX_THREAD = 21;
const CLAUDE_THREAD = 22;
const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
type Program = {
  name: "Codex" | "Claude"; kind: "codex" | "claude"; intent: string; body: string; title: string; thread: number; type: number; typed: number; sent: number;
  /** When it posted, on the reader's own clock. */ at_ms: number;
  /** What its thread's line says while the bot works on it. */ working: string;
};

/** The scene's bot, programs and posts, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  // Codex posts two minutes before the reader's now and Claude at it, so the times read the same in any still picture.
  const now = Date.now();
  const invest: DeskBot = {
    id: INVEST_ID, name: t("whatsNewScene.hideBots.invest"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const codex: Program = { name: "Codex", kind: "codex", intent: "news", body: t("whatsNewScene.hideBots.post"), title: t("whatsNewScene.hideBots.session"), thread: CODEX_THREAD, type: CODEX_TYPE, typed: CODEX_TYPED, sent: CODEX_SENT, at_ms: now - 2 * MINUTE, working: t("whatsNewScene.hideBots.reading") };
  const claude: Program = { name: "Claude", kind: "claude", intent: "brief", body: t("whatsNewScene.localHide.claudePost"), title: t("whatsNewScene.localHide.claudeTitle"), thread: CLAUDE_THREAD, type: CLAUDE_TYPE, typed: CLAUDE_TYPED, sent: CLAUDE_SENT, at_ms: now, working: t("whatsNewScene.localHide.claudeWorking") };
  return {
    now, invest, codex, claude,
    oldPost: t("whatsNewScene.hideBots.oldPost"), oldReply: t("whatsNewScene.hideBots.oldReply"),
    started: t("whatsNewScene.localHide.started"), done: t("whatsNewScene.localHide.done"),
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= CLAUDE_SENT) return "claude-sent";
  if (at >= CLAUDE_TYPE) return "claude-typing";
  if (at >= DONE) return "done";
  if (at >= ANSWERED) return "answered";
  if (at >= OPENED) return "opened";
  if (at >= CODEX_SENT) return "codex-sent";
  if (at >= CODEX_TYPE) return "codex-typing";
  return "still";
}

type Part = { text: string; strong?: boolean; /** Kept on one line, so a line never breaks after an option's dashes. */ whole?: boolean };

/** The command a program runs, in parts, `--from` and its name standing out as the part that names the program. */
function commandParts(program: Program, bot: string): Part[] {
  return [
    { text: `hide bot send ${bot} ` },
    { text: `--from ${program.name}`, strong: true, whole: true },
    { text: " " },
    { text: `--intent ${program.intent}`, whole: true },
    { text: " " },
    { text: "--body", whole: true },
    { text: ` "${program.body}"` },
  ];
}

/** How many letters of the command stand typed by `at`: none before typing, all once typed. */
function typedLetters(total: number, program: Program, at: number): number {
  if (at < program.type) return 0;
  return Math.round(total * Math.min(1, (at - program.type) / (program.typed - program.type)));
}

/** The thread a program's post opened, as its row and line read it at `at`: at work, then answered. */
function threadOf(program: Program, at: number, told: Story): DeskThreadRow {
  const part: Partial<DeskThreadRow> = { opener: { kind: "operator", from: program.name }, origin: undefined, source: "program", sessions: 1 };
  const done = program.name === "Codex" && at >= DONE;
  return sceneThread(program.thread, INVEST_ID, program.title, program.at_ms, 1, done
    ? { ...part, mark: "done", unread: true, replies: 2, preview: { kind: "text", text: told.done } }
    : { ...part, state: "thinking", mark: "going", working_line: program.working });
}

export function LocalHideScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const opened = at >= OPENED;
  const point = usePointerAt(scene, at >= POINT ? `[data-desk-thread-row="${CODEX_THREAD}"]` : null, { left: 70, top: 70 }, at);
  // The places the bot's talk from outside came from, the one that moved last first.
  const places = [told.claude, told.codex].filter((program) => at >= program.sent);
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="local-hide" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {/* The programs on this computer, outside Hide: each runs `hide` itself. */}
      <div className="flex shrink-0 gap-md p-md" data-scene-programs="true">
        {[told.codex, told.claude].map((program) => <ProgramWindow key={program.name} program={program} bot={told.invest.name} at={at} />)}
      </div>
      {/* Hide's window: the bot's room, its talk at the left and 개요 › 외부 대화 at the right. */}
      <div className="flex min-h-0 flex-1 border-t border-border" data-scene-room={INVEST_ID}>
        <div className="flex min-w-0 flex-1 flex-col" data-scene-open={opened ? CODEX_THREAD : "conversation"}>
          {opened ? <CodexThread at={at} told={told} /> : <Conversation told={told} />}
        </div>
        <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-outside={places.map((program) => program.name).join(",")}>
          <GlancePageFrame title={t("ask.overview.titleNone")} onBack={noop} onFold={noop}>
            <>
              {places.length === 0 ? <p className="text-body text-muted-foreground">{t("externalTools.overview.empty")}</p> : null}
              {places.map((program) => <Place key={program.name} program={program} at={at} told={told} />)}
            </>
          </GlancePageFrame>
        </div>
      </div>
      <ScenePointer {...point} shown={at >= POINT && at < OPENED + 600} pressed={at >= PRESS && at < PRESS + 250} />
    </div>
  );
}

/** A program's window: its mark and name over the command it types and runs, and what `hide` printed (`thread_cli.rs`, `draw`). */
function ProgramWindow({ program, bot, at }: { program: Program; bot: string; at: number }) {
  const parts = commandParts(program, bot);
  const letters = typedLetters(parts.reduce((sum, part) => sum + Array.from(part.text).length, 0), program, at);
  const ran = at >= program.sent;
  let left = letters;
  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-border bg-card shadow-raised" data-scene-program={program.name} data-scene-program-ran={ran ? "true" : "false"}>
      <div className="flex h-(--size-control) shrink-0 items-center gap-xs border-b border-border px-sm text-caption font-semibold text-foreground">
        <AgentMark kind={program.kind} className="size-(--size-icon-sm)" />
        <span className="truncate">{program.name}</span>
      </div>
      {/* Tall enough for the command and what it printed, so the window keeps its height as the words come in. */}
      <div className="flex min-h-[7lh] flex-col gap-xs p-sm font-mono text-caption">
        <p className="whitespace-pre-wrap break-words text-subtle-foreground" data-scene-command={program.name}>
          <span className="text-muted-foreground">$ </span>
          {parts.map((part, index) => {
            const shown = Array.from(part.text).slice(0, Math.max(0, left)).join("");
            left -= Array.from(part.text).length;
            return shown ? <span key={index} className={cn(part.strong && "font-semibold text-foreground", part.whole && "whitespace-nowrap")}>{shown}</span> : null;
          })}
          {at >= program.type && !ran ? <span className="text-foreground">▍</span> : null}
        </p>
        {ran ? <p className="wns-fade whitespace-pre-wrap text-muted-foreground" data-scene-printed={program.name}>{`sent in thread #${program.thread}, item 1; wait for its answer with hide bot read ${program.thread} --after 1 --wait`}</p> : null}
      </div>
    </div>
  );
}

/** The bot's own conversation before a thread is opened: what the operator said there, untouched by the programs' posts. */
function Conversation({ told }: { told: Story }) {
  // Earlier the same day, so its times read before the programs'.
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

/** Codex's thread, opened: its post under `나 · Codex에서`, then the bot's answers, at work until it is done. */
function CodexThread({ at, told }: { at: number; told: Story }) {
  const posted = told.codex.at_ms;
  const replies = [
    ...(at >= ANSWERED ? [sceneAnswer(2, "claude", told.started, posted + MINUTE)] : []),
    ...(at >= DONE ? [sceneAnswer(3, "claude", told.done, posted + 4 * MINUTE)] : []),
  ];
  const first = { item: 1, text: told.codex.body, mentions: [], attachments: [], at_ms: posted, replies: replies.length, author: { kind: "operator" as const, from: told.codex.name } };
  return (
    <>
      <ThreadHead thread={CODEX_THREAD} title={told.codex.title} workspace={null} files={null} onClose={noop} panel={null} chips={null} />
      <div className="flex min-h-0 flex-1 flex-col justify-start overflow-hidden pt-sm" data-scene-thread={CODEX_THREAD}>
        <SceneTalk bot={told.invest} first={first} items={replies} threads={[]} working={at < DONE ? { phase: "thinking", since: null } : null} />
      </div>
    </>
  );
}

/** One program's place in 외부 대화: its name and how many threads came, over their rows. */
function Place({ program, at, told }: { program: Program; at: number; told: Story }) {
  const { t } = useInterfaceTranslation();
  const row = threadOf(program, at, told);
  const words = rowWords(row, { live: null, ask: null, resting: null, mission: null, agent: agentProductName(row.agent) ?? "", jobs: {} }, t);
  return (
    <GlanceGroup name={program.name} end={<span className="shrink-0 tabular-nums">1</span>} label={program.name} data-scene-place={program.name}>
      <div className="wns-rise">
        <ThreadRowView number={row.number} title={row.title} mark={<ThreadMark row={row} />} words={words} row={row} onOpen={noop} />
      </div>
    </GlanceGroup>
  );
}

const noop = () => undefined;
