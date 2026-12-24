// The user docs' Hide Bot guide (site/src/content/docs/docs/guides/work-with-hide-bot.md): Hide's room at each moment the
// guide shows, in English words, over the room the bot automation scene draws. The conversation's page and a thread's
// are answered here as the core answers `desk_thread_call` `read`; nothing leaves the page.

import { useEffect, useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { DeskScreen } from "../DeskScreen";
import { TooltipProvider } from "../components/ui/tooltip";
import { botBox } from "../deskBoxes";
import { DEFAULT_BOT } from "../deskRoom";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import type { DeskBot, DeskItem, DeskSection, DeskThreadPage, DeskThreadRow } from "../snapshot";
import { AGENTS, automation, DAY, MINUTE, reply, row, showRoom, TALK, user, type Case } from "./BotAutomationScene";
import { useTalkStore } from "../voice/talk";
import { useVoiceStore } from "../voice/dictation";
import { talkSceneState, voiceSceneState } from "./voiceScene";

export const BOT_GUIDE_SCENES = [
  { state: "room", label: "Hide's room: two requests, a research thread with a report to read under its message, 개요 at the right" },
  { state: "morning", label: "A morning check made in words: the reply's automation card, every weekday at 09:00" },
  { state: "ci", label: "Tell me when a PR's CI ends: the reply's card waits on the checks of one pull request, once" },
  { state: "reminder", label: "A reminder that rings: the call at the conversation's foot with Done and Again in 30 minutes" },
  { state: "thread", label: "A long research job in a thread: the thread at the right with its report" },
  { state: "dictate", label: "Dictation in the room's box: the words heard so far, Cancel and Done" },
  { state: "talk", label: "Talk mode in the room's box: the words being spoken at the conversation's foot" },
  { state: "asks", label: "A thread that asks: its question card at the right, its line under the message in the warning colour" },
  { state: "automations", label: "The Automations tab: the bot's automations in their groups" },
] as const;

type SceneState = (typeof BOT_GUIDE_SCENES)[number]["state"];

const BOT = DEFAULT_BOT;
const HIDE: DeskBot = { id: BOT, name: "Hide", default: true, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 12, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6 };
const DESK: DeskSection = { selection: { agent: "claude", model: "opus", effort: "high" }, agents: AGENTS, settings: { enabled: true, location: "desk", threads_cap: null }, lane: { view_width: null, session_width: null }, bots: [HIDE] } as DeskSection;

/** The pull request the guide waits on, and its two neighbours in review; written `#${n}` so no word reads as a colour. */
const PR = 4139;
const ref = (n: number) => `#${n}`;

/** The research thread (`room`, `thread`) and the thread that asks (`asks`). */
const RESEARCH = 12;
const ASKING = 14;
const REPORT = "Two of the three keep a full copy on the device and sync in the background. The third needs a connection to open a note.\n\n| App | Works offline | How it merges |\n| --- | --- | --- |\n| Notes A | Yes | Last edit wins |\n| Notes B | Yes | Line by line |\n| Notes C | Read only | Server decides |\n\nNotes B's way fits us best: no edit is lost when two devices change the same note.";
/** The reminder's one time, the morning the guide's shots are taken on, and the next one the Automations tab lists. */
const ONCE = { kind: "once", date: "2026-12-21", time: "09:00" } as const;
const NEXT = { kind: "once", date: "2026-12-22", time: "09:00" } as const;

function sceneCase(state: SceneState, now: number): Case {
  const at = (minutes: number) => now - minutes * MINUTE;
  const own = (number: number, title: string, item: number, extra: Partial<DeskThreadRow> = {}) => row(number, now, title, { origin: { conversation: TALK, item, opened_by: "bot", asked_in: "conversation" }, ...extra }, BOT);
  const auto = (id: string, name: string, extra: Parameters<typeof automation>[2]) => automation(id, name, extra, BOT);
  const reviews = [user(1, at(130), "Which pull requests are waiting for review?"), reply(2, at(129), `Three are waiting: ${ref(PR)}, ${ref(PR + 2)} and ${ref(PR + 11)}. ${ref(PR)} has waited the longest, two days.`)];
  const research = [user(3, at(70), "Compare how three note apps handle offline sync and write me a short report"), reply(4, at(69), "That takes a while, so I started a thread for it. I will say here when the report is ready.")];
  const summary = "Report ready: two of three keep a full copy on the device";
  const researchRow = (extra: Partial<DeskThreadRow>) => own(RESEARCH, "Offline sync in note apps", 4, { replies: 2, summary, last_at_unix_ms: at(12), moved_at_unix_ms: at(12), last_reply_at_unix_ms: at(12), ...extra });
  const morning = auto("morning", "Morning check", {
    task: "Find questions I have not answered and new issues", schedule: { kind: "weekdays", time: "09:00" }, reads_as: { kind: "weekdays", time: "09:00" }, next_run_at_unix_ms: now + DAY,
    method: { line: "Looks at open discussions and new issues with gh", steps: ["List open discussions I have not answered.", "List issues opened since the last run."], miss: "If gh is signed out, leave the run as not checked." },
    origin: { thread: TALK, item: 6 },
  });
  const ci = auto("ci", `CI on ${ref(PR)}`, { task: `Say how the checks on ${ref(PR)} ended`, schedule: { kind: "wait", target: { ci: PR } }, reads_as: { kind: "wait", target: { ci: PR } }, next_run_at_unix_ms: null });
  const comments = auto("comments", "New comments", { task: "Find new comments that need an answer", schedule: { kind: "every_minutes", minutes: 30 }, reads_as: { kind: "every_minutes", minutes: 30 }, next_run_at_unix_ms: now + 20 * MINUTE, thread: { number: 9, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: at(10), outcome: "nothing" }, quiet: 6, found_at_unix_ms: now - DAY } });
  const base: Case = { items: [...reviews, ...research], rows: [researchRow({ unread: true, mark: "done" })], asks: [], automations: [comments], thread: null, tab: "overview" };
  switch (state) {
    case "room":
    case "dictate":
    case "talk":
      return base;
    case "morning":
      return {
        ...base,
        items: [...base.items, user(5, at(1), "Every weekday at 9, tell me about questions I have not answered and new issues"), reply(6, at(0), "I will check every weekday at 09:00 and tell you only when there is something.")],
        automations: [morning, comments],
      };
    case "ci":
      return {
        ...base,
        items: [...base.items, user(5, at(1), `Tell me when the CI on ${ref(PR)} ends`), reply(6, at(0), `I will tell you when the checks on ${ref(PR)} end.`)],
        automations: [{ ...ci, origin: { thread: TALK, item: 6 } }, comments],
      };
    case "reminder": {
      const question = "Time to send the tax papers. The three files you put together last week are open in Files.";
      const call = auto("tax", "Send the tax papers", {
        task: "Remind me to send the tax papers", schedule: ONCE, reads_as: ONCE, notify: "call", origin: { thread: TALK, item: 6 },
        thread: { number: 15, bot: BOT, state: "asking", ask: { item: 3, question, choices: ["Done", "Again in 30 minutes"], at_ms: at(0), call: true } },
      });
      return {
        ...base,
        items: [user(5, at(14 * 60), "Call me tomorrow at 9 to send the tax papers"), reply(6, at(14 * 60 - 1), "I will call you tomorrow at 09:00.")],
        rows: [row(15, now, "Send the tax papers", { opener: { kind: "automation", id: "tax", name: "Send the tax papers", day: "" }, origin: { conversation: TALK, item: 6, opened_by: "bot", asked_in: "conversation" }, state: "asking", mark: "turn" }, BOT)],
        automations: [call, comments],
        asks: [{ id: "desk:15:3", thread: 15, bot: BOT, title: "Send the tax papers", since_unix_ms: at(0), ask: { kind: "question", line: "Time to send the tax papers." }, menu: { replies: 0, unread: false, running: 0 } }],
      };
    }
    case "thread": {
      const opened = researchRow({ mark: "quiet" });
      const items: DeskItem[] = [
        reply(2, at(68), "I will read each app's own help pages on offline use, then try a note with the network off where a free plan allows it."),
        reply(3, at(12), REPORT),
      ];
      return { ...base, rows: [opened], thread: threadPage(opened, "Compare three note apps' offline sync and write a short report.", items, at(69)), tab: "threads" };
    }
    case "asks": {
      const question = "Two pull requests change the same screen. Should the notes name them as one change?";
      const ask = { id: `desk:${ASKING}:3`, thread: ASKING, bot: BOT, title: "Release notes for 1.5.1", since_unix_ms: at(2), menu: { replies: 0, unread: false, running: 0 }, ask: { kind: "bot" as const, line: question } };
      const asking = own(ASKING, "Release notes for 1.5.1", 6, { replies: 2, state: "asking", mark: "turn" });
      const page = threadPage(asking, "Write the release notes for 1.5.1 from the merged pull requests.", [
        reply(2, at(7), "I read the 23 pull requests merged since 1.5.0 and grouped them by screen."),
        { kind: "ask", id: 3, question, choices: ["Name them as one change", "Keep them apart"], session: null, at_ms: at(2), answer: null } as DeskItem,
      ], at(8));
      return {
        ...base,
        items: [...base.items, user(5, at(9), "Write the release notes for 1.5.1 from the merged pull requests"), reply(6, at(8), "I started a thread for the release notes.")],
        rows: [...base.rows, asking], thread: page, tab: "threads", asks: [ask],
      };
    }
    case "automations": {
      const found = { ...morning, thread: { number: 16, bot: BOT, state: "done" as const }, outcomes: { last: { at_unix_ms: at(0), outcome: "found" as const, note: "2 unanswered questions, 1 new issue" } } };
      const call = auto("tax", "Send the tax papers", { task: "Remind me to send the tax papers", schedule: NEXT, reads_as: NEXT, notify: "call", next_run_at_unix_ms: now + DAY });
      const ended = [1, 2].map((index) => auto(`ended-${index}`, `Past job ${index}`, { thread: { number: 2 + index, bot: BOT, state: "done" }, ended_at_unix_ms: now - index * DAY }));
      return { ...base, automations: [found, { ...ci, thread: { number: 17, bot: BOT, state: "done" } }, comments, call, ...ended], tab: "automations" };
    }
  }
}

/** A thread the bot started from its reply, as the core's `read` answers it. */
function threadPage(own: DeskThreadRow, words: string, items: DeskItem[], at: number): DeskThreadPage {
  const author = { kind: "bot" as const, id: BOT, name: HIDE.name };
  return {
    row: own, agent: "claude", model: "opus", effort: "high", profile: null, items, more: false,
    head: { item: 1, text: words, mentions: [], attachments: [], at_unix_ms: at, author },
    start: { item: own.origin?.item ?? 0, text: "", mentions: [], attachments: [], at_unix_ms: at, author, agent: "claude" },
    queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [],
  } as DeskThreadPage;
}

/** Seeds the window's dictation and talk stores for the room's box, with English words heard. */
function speak(state: SceneState, now: number): void {
  const box = botBox(BOT);
  const heard = (session: ReturnType<typeof voiceSceneState>["session"], phrases: string[]) => (session ? { session: { ...session, phrases } } : {});
  if (state === "talk") {
    const { voice, talk } = talkSceneState("talk-listening", box, now);
    useVoiceStore.setState({ ...voice, ...heard(voice.session, [`Tell me when the CI on ${ref(PR)} ends`]) });
    useTalkStore.setState({ talk });
    return;
  }
  const voice = voiceSceneState(state === "dictate" ? "voice-listening" : "voice-idle", box, now);
  useVoiceStore.setState({ ...voice, ...heard(voice.session, ["Which pull requests merged yesterday", "still need a check on Windows"]) });
  useTalkStore.setState({ talk: null });
}

export function BotGuideScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "en"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = (params.get("state") ?? "room") as SceneState;
  if (!BOT_GUIDE_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown bot guide scene ${state}`);
  const now = useMemo(() => Date.now(), []);
  const actions = useMemo(() => createActions(() => true), []);
  // The room's box mounts once the conversation's page is read, and a box resets the window's dictation as it mounts,
  // so the words heard are seeded after it.
  useEffect(() => {
    const timer = window.setTimeout(() => speak(state, now), 500);
    return () => window.clearTimeout(timer);
  }, [state, now]);
  useLayoutEffect(() => showRoom(sceneCase(state, now), DESK, BOT, theme, now), [state, theme, now]);
  return (
    <TooltipProvider>
      <div className="flex h-screen min-h-0 bg-background text-foreground" data-bot-guide-scene={state}>
        <DeskScreen actions={actions} />
      </div>
    </TooltipProvider>
  );
}
