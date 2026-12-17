// What's new scene for calling Hide from other AI tools, on Hide's real screen. Over the 투자 bot's room stand two
// groups of apps. This computer's AI tools (Claude, the Codex app, Orca, Herdr) run `hide` directly as the operator,
// with no connection, so each drives a different part of all of Hide: Claude starts an agent, Codex lists the agents at
// work, Orca hands the 투자 bot work, Herdr adds an automation (`hide guide bots`; parent and Conductor roles keep their
// own sessions, so none is drawn). Set apart, the assistants outside Hide join one bot through a bot connection: Pickle
// at work, Muse and Claude Duet muted. In the room, `개요 › 외부 대화` gathers the bot's talk from outside by where it
// came from (`OutsideTalks`): Orca's thread under `Orca`, then Pickle's under its connection's name; the pointer opens
// Orca's, which heads with the post under `나 · Orca에서` (`AuthorName`), and the bot answers there and works on it.
// Drawn from the room's own parts and words (`DeskChatHead`, `ThreadHead`, `SceneTalk`, `GlancePageFrame`,
// `GlanceGroup`, `ThreadRowView`); the app strip is the scene's own, each app's own mark: Claude's and Codex's as Hide
// bundles them (`agentLogo`), Orca's app icon and Herdr's logo as their repositories publish them, and the assistants'
// App Store icons, the same files the connections scene uses, all copied small beside this file. The bot, the commands'
// subjects and the posts are examples, never the operator's.

import { useMemo, useRef } from "react";
import { agentProductName } from "../../agentAdapters";
import { agentLogo } from "../../agentLogos";
import { nowParts } from "../../deskNow";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot, DeskThreadOpener, DeskThreadRow } from "../../snapshot";
import { rowWords } from "../../talkLines";
import { ThreadHead } from "../desk/desk-thread-panel";
import { DeskChatHead } from "../desk/desk-room";
import { GlanceGroup, GlancePageFrame } from "../desk/glance-panel";
import { ThreadMark } from "../desk/thread-mark";
import { ThreadRowView } from "../desk/thread-row";
import { StatusMark } from "../status-mark";
import { sceneAnswer, SceneTalk, sceneThread, sceneSaid } from "./bot-talk";
import claudeDuetIcon from "./claude-duet.png";
import herdrIcon from "./herdr.svg";
import museIcon from "./muse.png";
import orcaIcon from "./orca.png";
import pickleIcon from "./pickle.png";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const LOCAL_HIDE_LOOP_MS = 9_000;
/** Each app of this computer runs its command in turn; its result shows a moment later. */
const APP_RUNS = [300, 900, 1_500, 2_100];
const RESULT_AFTER = 400;
/** Orca's is the third: its thread joins 외부 대화 under Orca once its result shows. */
const ORCA_IN = APP_RUNS[2]! + RESULT_AFTER;
/** Pickle, outside, hands the bot work over its connection; its thread comes in at the top. */
const PICKLE_RUNS = 2_700;
const PICKLE_IN = 3_200;
/** The pointer goes to Orca's row and opens the thread. */
const POINT = 3_600;
const PRESS = 4_200;
const OPENED = 4_300;
/** The bot answers in the thread and works on it, then is done. */
const ANSWERED = 5_000;
const DONE = 6_200;
/** The moment a still picture shows: every app's result, both threads in 외부 대화, Orca's open and answered. */
export const LOCAL_HIDE_STILL_MS = 7_200;

const MINUTE = 60_000;
const INVEST_ID = "invest";
const ORCA_THREAD = 21;
const PICKLE_THREAD = 22;
const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];
/** An app of this computer, the command it runs and what it did, as its line in the strip reads. */
type App = { name: string; icon: string | null; command: string; result: string };
/** A thread a post from outside the room opened: who wrote it, its words, and what its line says. */
type Talk = { opener: DeskThreadOpener; source: "program" | "connection"; place: string; body: string; title: string; working: string; thread: number; in: number; at_ms: number };

/** The scene's apps, assistants, bot and posts, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  // Orca posts two minutes before the reader's now and Pickle at it, so the times read the same in any still picture.
  const now = Date.now();
  const bot = t("whatsNewScene.hideBots.invest");
  const invest: DeskBot = {
    id: INVEST_ID, name: bot, default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const apps: App[] = [
    { name: "Claude", icon: agentLogo("claude"), command: "hide agent spawn --repo ~/app …", result: t("whatsNewScene.localHide.spawned") },
    { name: "Codex", icon: agentLogo("codex"), command: "hide agent list", result: t("whatsNewScene.localHide.listed") },
    { name: "Orca", icon: orcaIcon, command: `hide bot send ${bot} …`, result: t("whatsNewScene.localHide.handed") },
    { name: "Herdr", icon: herdrIcon, command: "hide automation add …", result: t("whatsNewScene.localHide.automated") },
  ];
  // Pickle reads 피클 in Korean; Muse and Claude Duet read the same in every language.
  const pickle = t("whatsNewScene.localHide.pickle");
  const orca: Talk = { opener: { kind: "operator", from: "Orca" }, source: "program", place: "Orca", body: t("whatsNewScene.hideBots.post"), title: t("whatsNewScene.hideBots.session"), working: t("whatsNewScene.hideBots.reading"), thread: ORCA_THREAD, in: ORCA_IN, at_ms: now - 2 * MINUTE };
  const outside: Talk = { opener: { kind: "connection", id: "pickle", name: pickle }, source: "connection", place: pickle, body: t("whatsNewScene.localHide.briefTitle"), title: t("whatsNewScene.localHide.briefTitle"), working: t("whatsNewScene.localHide.briefWorking"), thread: PICKLE_THREAD, in: PICKLE_IN, at_ms: now };
  return {
    now, invest, apps, pickle, orca, outside, others: [{ name: "Muse", icon: museIcon }, { name: "Claude Duet", icon: claudeDuetIcon }],
    oldPost: t("whatsNewScene.hideBots.oldPost"), oldReply: t("whatsNewScene.hideBots.oldReply"),
    started: t("whatsNewScene.localHide.started"), done: t("whatsNewScene.localHide.done"),
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= DONE) return "done";
  if (at >= ANSWERED) return "answered";
  if (at >= OPENED) return "opened";
  if (at >= PICKLE_IN) return "outside-in";
  if (at >= PICKLE_RUNS) return "outside-runs";
  if (at >= APP_RUNS[0]!) return "apps-run";
  return "still";
}

/** The thread a post from outside the room opened, as its row reads it at `at`: at work, then answered. */
function threadOf(talk: Talk, at: number, told: Story): DeskThreadRow {
  const part: Partial<DeskThreadRow> = { opener: talk.opener, origin: undefined, source: talk.source, sessions: 1 };
  const done = talk === told.orca && at >= DONE;
  return sceneThread(talk.thread, INVEST_ID, talk.title, talk.at_ms, 1, done
    ? { ...part, mark: "done", unread: true, replies: 2, preview: { kind: "text", text: told.done } }
    : { ...part, state: "thinking", mark: "going", working_line: talk.working });
}

export function LocalHideScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const opened = at >= OPENED;
  const point = usePointerAt(scene, at >= POINT ? `[data-desk-thread-row="${ORCA_THREAD}"]` : null, { left: 70, top: 70 }, at);
  // The places the bot's talk from outside came from, the one that moved last first.
  const places = [told.outside, told.orca].filter((talk) => at >= talk.in);
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="local-hide" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      <div className="flex shrink-0 gap-lg px-lg pt-lg pb-md">
        {/* This computer: each app runs `hide` itself, with no connection, and drives its own part of Hide. */}
        <section className="flex min-w-0 flex-1 flex-col gap-sm" data-scene-side="local">
          <SideHead name={t("whatsNewScene.localHide.thisComputer")} note={t("whatsNewScene.localHide.whole")} />
          <div className="grid grid-cols-[auto_auto_minmax(0,1fr)_auto] items-center gap-x-sm gap-y-sm">
            {told.apps.map((app, index) => <AppLine key={app.name} app={app} at={at} runs={APP_RUNS[index]!} />)}
          </div>
        </section>
        {/* Outside Hide: the assistants that join one bot through a bot connection. */}
        <section className="flex w-(--size-sidebar-ideal) shrink-0 flex-col gap-sm border-l border-border pl-lg" data-scene-side="outside">
          <SideHead name={t("externalTools.dialog.outside")} note={`${t("externalTools.mode.bot")} · ${t("whatsNewScene.connections.onlyBot")}`} />
          <div className={cn("flex h-(--size-control-lg) items-center gap-sm", at < PICKLE_RUNS && "opacity-(--opacity-dimmed)")} data-scene-assistant="pickle" data-scene-assistant-lit={at >= PICKLE_RUNS ? "true" : "false"}>
            <Icon src={pickleIcon} />
            <span className="text-body font-semibold">{told.pickle}</span>
            {at >= PICKLE_RUNS ? <span className="wns-fade flex items-center gap-xs text-caption text-muted-foreground"><StatusMark mark="going" />{t("whatsNewScene.localHide.handed")}</span> : null}
          </div>
          {told.others.map((other) => (
            <div key={other.name} className="flex h-(--size-control-lg) items-center gap-sm opacity-(--opacity-dimmed)" data-scene-assistant={other.name}>
              <Icon src={other.icon} />
              <span className="text-body text-muted-foreground">{other.name}</span>
            </div>
          ))}
        </section>
      </div>
      {/* Hide's window: the bot's room, its talk at the left and 개요 › 외부 대화 at the right. */}
      <div className="flex min-h-0 flex-1 border-t border-border" data-scene-room={INVEST_ID}>
        <div className="flex min-w-0 flex-1 flex-col" data-scene-open={opened ? ORCA_THREAD : "conversation"}>
          {opened ? <OrcaThread at={at} told={told} /> : <Conversation told={told} />}
        </div>
        <div className="flex w-(--size-sidebar-ideal) shrink-0 flex-col border-l border-border bg-sidebar" data-scene-outside={places.map((talk) => talk.place).join(",")}>
          <GlancePageFrame title={t("ask.overview.titleNone")} onBack={noop} onFold={noop}>
            <>
              {places.length === 0 ? <p className="text-body text-muted-foreground">{t("externalTools.overview.empty")}</p> : null}
              {places.map((talk) => <Place key={talk.place} talk={talk} at={at} told={told} />)}
            </>
          </GlancePageFrame>
        </div>
      </div>
      <ScenePointer {...point} shown={at >= POINT && at < OPENED + 600} pressed={at >= PRESS && at < PRESS + 250} />
    </div>
  );
}

/** A side's name, and under it how its apps reach Hide. */
function SideHead({ name, note }: { name: string; note: string }) {
  return (
    <p className="flex min-w-0 flex-col text-caption">
      <span className="font-semibold text-foreground">{name}</span>
      <span className="text-muted-foreground" data-scene-side-note="true">{note}</span>
    </p>
  );
}

/** An app of this computer: its mark and name, the command it runs, and what it did, bigger than the command; lit from its run. */
function AppLine({ app, at, runs }: { app: App; at: number; runs: number }) {
  const ran = at >= runs;
  const done = at >= runs + RESULT_AFTER;
  // One row of the strip's grid, so the names, the commands and the results stand in columns.
  const quiet = !ran && "opacity-(--opacity-dimmed)";
  return (
    <div className="contents" data-scene-app={app.name} data-scene-app-done={done ? "true" : "false"}>
      <span className={cn("flex", quiet)}><Icon src={app.icon} /></span>
      <span className={cn("text-caption text-subtle-foreground", quiet)}>{app.name}</span>
      <span className={cn("truncate font-mono text-micro text-muted-foreground", quiet)} data-scene-command={app.name}>{app.command}</span>
      <span className={cn("text-body font-semibold", done ? "wns-fade text-foreground" : "invisible")} data-scene-result={app.name}>{app.result}</span>
    </div>
  );
}

/** An app's own mark, rounded as an app icon is. */
function Icon({ src }: { src: string | null }) {
  return <span className="flex size-(--size-control) shrink-0 overflow-hidden rounded-md bg-(--logo-plate)">{src ? <img src={src} alt="" className="size-full object-contain" draggable={false} /> : null}</span>;
}

/** The bot's own conversation before a thread is opened: what the operator said there, untouched by the posts from outside. */
function Conversation({ told }: { told: Story }) {
  // Earlier the same day, so its times read before the posts from outside.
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

/** Orca's thread, opened: its post under `나 · Orca에서`, then the bot's answers, at work until it is done. */
function OrcaThread({ at, told }: { at: number; told: Story }) {
  const posted = told.orca.at_ms;
  const replies = [
    ...(at >= ANSWERED ? [sceneAnswer(2, "claude", told.started, posted + MINUTE)] : []),
    ...(at >= DONE ? [sceneAnswer(3, "claude", told.done, posted + 2 * MINUTE)] : []),
  ];
  const first = { item: 1, text: told.orca.body, mentions: [], attachments: [], at_ms: posted, replies: replies.length, author: told.orca.opener };
  return (
    <>
      <ThreadHead thread={ORCA_THREAD} title={told.orca.title} workspace={null} files={null} onClose={noop} panel={null} chips={null} />
      <div className="flex min-h-0 flex-1 flex-col justify-start overflow-hidden pt-sm" data-scene-thread={ORCA_THREAD}>
        <SceneTalk bot={told.invest} first={first} items={replies} threads={[]} working={at < DONE ? { phase: "thinking", since: null } : null} />
      </div>
    </>
  );
}

/** One place in 외부 대화, as `OutsideTalks` draws it: its name and how many threads came, over their rows. */
function Place({ talk, at, told }: { talk: Talk; at: number; told: Story }) {
  const { t } = useInterfaceTranslation();
  const row = threadOf(talk, at, told);
  const words = rowWords(row, { live: null, ask: null, resting: null, mission: null, agent: agentProductName(row.agent) ?? "", jobs: {} }, t);
  return (
    <GlanceGroup name={talk.place} end={<span className="shrink-0 tabular-nums">1</span>} label={talk.place} data-scene-place={talk.source}>
      <div className="wns-rise">
        <ThreadRowView number={row.number} title={row.title} mark={<ThreadMark row={row} />} words={words} row={row} onOpen={noop} />
      </div>
    </GlanceGroup>
  );
}

const noop = () => undefined;
