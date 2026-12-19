// The phone's list, device sheet, Settings tab and its language sheet, missions tab, mission page, PR tab, pull
// request page with its merge and hand-over sheets, and the 볼 것 tab with its
// viewers from production parts with invented rows (PRD mobile-companion-ui
// B1-B9, B10-B19, B28, B31-B44, doop final board F1, F2, F8, F9, F10 and
// F11). No socket.

import { useLayoutEffect, useState } from "react";
import { TooltipProvider } from "../components/ui/tooltip";
import { useFollowInterfaceLanguage, useInterfaceTranslation } from "../i18n/translator";
import { DeviceConnecting } from "../mobile/HostList";
import { AddScreen } from "../mobile/StartScreens";
import { ListScreen } from "../mobile/App";
import { SettingsScreen } from "../mobile/SettingsScreen";
import { BotRoom } from "../mobile/BotRoom";
import { BotStart, BotThread } from "../mobile/BotThread";
import { BotThreadList } from "../mobile/BotThreadList";
import { Detail } from "../mobile/Detail";
import { MissionDetail } from "../mobile/MissionDetail";
import { MissionsScreen } from "../mobile/MissionsScreen";
import { PrDetail } from "../mobile/PrDetail";
import { PrsScreen } from "../mobile/PrsScreen";
import { confirmOf, prHostOf } from "../mobile/prModel";
import type { PhoneBot, PhoneBotAsk, PhoneThreadPage, PhoneThreadRow } from "../mobile/protocol";
import type { DeskAgent } from "../snapshot";
import { noticeItem } from "../noticeStandIn";
import { patch, usePhone } from "../mobile/store";
import "../mobile/mobile.css";
import { PRESETS_MISSION, RELEASE_MISSION, phoneMissions } from "./mobilePhoneMissionsData";
import { AGENT_PR, FAILED_PR, READY_PR, phoneFeedback, phonePrs } from "./mobilePhonePrsData";
import { ASKING, START_ITEM, TALK, phoneBotAutomations, phoneBotTalk, trailerMission } from "./mobilePhoneBotData";
import { PHONE_FILLED, PHONE_VOICE_SCENES, phoneVoiceStandIn, usePhoneVoiceScene, type PhoneVoiceSceneState } from "./voiceScene";
import { ADD_HINT_MACHINES, PHONE_LOOK_SCENES, PHONE_MAC, PHONE_ROOM, gatheredWatch, phoneDevices, phoneGroups, phoneConversationDetail, phoneLeftoverDetail, phoneLookDetail, phoneLookGroups, seedPairedMac, type PhoneLookScene } from "./mobilePhoneSceneData";

export type PhoneSceneState = "phone-connecting" | "phone-add" | "phone-list" | "phone-agents-no-bots" | "phone-gathered" | "phone-add-hint" | "phone-list-cut" | "phone-devices" | "phone-settings" | "phone-settings-sheet" | "phone-missions" | "phone-missions-cut" | "phone-mission" | "phone-mission-views" | "phone-mission-presets" | "phone-mission-net" | "phone-mission-net-parent" | "phone-mission-net-old" | PhonePrScene | PhoneLookScene | "phone-leftover" | "phone-conversation" | "phone-conversation-rail" | "phone-conversation-notices" | "phone-bot-thread" | "phone-bot-room" | PhoneTalkScene | "phone-bot-model" | "phone-bot-model-long" | "phone-bot-model-older";

/** A bot's lasting conversation (drawings 14-1 to 14-5): the conversation, a new thread written from a message, a thread that asks, its threads, and its box while its agent is signed out. */
const PHONE_TALK_SCENES = ["phone-bot-talk", "phone-bot-talk-start", "phone-bot-talk-thread", "phone-bot-talk-threads", "phone-bot-talk-blocked", "phone-bot-auto", "phone-bot-auto-list", ...PHONE_VOICE_SCENES.map((one) => one.state)] as const;
type PhoneTalkScene = (typeof PHONE_TALK_SCENES)[number];

/** The pull request tab's own scenes: the list, a page, the merge confirmation and the hand-over sheet. */
const PHONE_PR_SCENES = ["phone-prs", "phone-pr", "phone-pr-agent", "phone-pr-merge", "phone-pr-delegate"] as const;
type PhonePrScene = (typeof PHONE_PR_SCENES)[number];

/** The pull request a page state opens: the failing one for the hand-over, the one an agent works on for its row, else the one that can merge. */
const PR_PAGE: Partial<Record<PhoneSceneState, string>> = { "phone-pr": READY_PR, "phone-pr-agent": AGENT_PR, "phone-pr-merge": READY_PR, "phone-pr-delegate": FAILED_PR };

/** The core's own start catalog for a hand-over: the kind and model the desktop remembered. */
const CATALOG = {
  targets: [],
  core_platform: "macos aarch64",
  kinds: [{ id: "claude", models: ["opus", "sonnet"] }, { id: "codex", models: ["gpt-5"] }],
  remembered: { kind: "claude", models: { claude: "opus" } },
};

/** A Hide Bot thread on the phone whose agent reported its context (`phone-bot-thread`): the reply box draws the share before send. */
const BOT_THREAD = 12;
const BOT_NOW = Date.UTC(2026, 11, 5, 9, 0);
const PHONE_BOT: PhoneBot = { id: "deploy", name: "Deploy", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: "Opus 5.5", effort: "High", unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false };
const BOT_ROW: PhoneThreadRow = { number: BOT_THREAD, bot: "deploy", at_unix_ms: BOT_NOW - 600_000, last_at_unix_ms: BOT_NOW - 60_000, last_reply_at_unix_ms: BOT_NOW - 60_000, agent: "claude", title: "1.3.2 서명 확인해 줘", files: 0, replies: 1, sessions: 0, state: "done", wait: null, unread: true, mark: "done", mark_read: false, blocked: null, rev: 3, line: { kind: "text", text: "서명이 맞아요." } };
/**
 * The room of a computer whose bots keep a list of posts (`phone-bot-room`): one whose thread rests and one whose turn runs.
 */
const WORKING_ROW: PhoneThreadRow = { ...BOT_ROW, number: BOT_THREAD + 1, at_unix_ms: BOT_NOW - 90_000, last_at_unix_ms: BOT_NOW - 90_000, last_reply_at_unix_ms: undefined, title: "지금 돌고 있는 일들 어디까지 왔어요?", replies: 0, state: "thinking", mark: "going", rev: 1, line: null };
const BOT_PAGE: PhoneThreadPage = {
  row: BOT_ROW,
  head: { item: 1, text: "1.3.2 서명 확인해 줘", mentions: [], files: [], at_unix_ms: BOT_NOW - 600_000 },
  items: [{ kind: "reply", id: 2, agent: "claude", text: "서명이 맞아요. 바꾼 점은 두 가지예요.\n\n1. **POINT 01:** 다섯 칸 이름을 바꿨어요.\n   - 권한 · Part 1: \"뭘 실행할지 몰라서, 에이전트를 두고 자리를 비울 수가 없어요\"\n   - 맥락 · Part 2\n   - 비용 · Part 3\n2. **POINT 02:** 제목을 \"실무를 재현한 실습 프로젝트\"로 바꾸고 3.5만 줄은 뺐어요.\n\n인증서는 2027년 3월까지 유효해요.", at_ms: BOT_NOW - 60_000, state: "done", sessions: [], missions: [] }],
  more: false,
  queued: [],
  context: { used: 45_096, size: 1_000_000 },
};

/**
 * A thread on a computer that takes picks from the phone, whose session ran with the agent's default (`phone-bot-model`):
 * its bar says `기본 · Opus 5.5` by the desktop's rule, the records' `claude-opus-5-5` read as the entry that runs as it;
 * `phone-bot-model-long` a model no entry runs as, which reads as written and is cut on one line; `phone-bot-model-older`
 * a computer that sends no choice, whose bar says the pick or `기본` alone.
 */
const BOT_AGENTS: DeskAgent[] = [{
  id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login",
  models: [{ id: "default", label: "Default (recommended)" }, { id: "opus", label: "Opus 5.5", runs: "claude-opus-5-5" }, { id: "sonnet", label: "Sonnet 5.5", runs: "claude-sonnet-5-5" }],
  efforts: [{ id: "high", label: "High" }, { id: "xhigh", label: "Xhigh" }],
  profiles: [],
}];
function modelPage(state: PhoneSceneState): PhoneThreadPage {
  const selection = { agent: "claude" as const, model: null, effort: null, profile: null };
  if (state === "phone-bot-model-older") return { ...BOT_PAGE, selection };
  const model = state === "phone-bot-model-long" ? "claude-opus-5-5-20261201-long-context-preview" : "claude-opus-5-5";
  return { ...BOT_PAGE, selection, choice: { model: { value: model, from: "replied" }, effort: { value: "xhigh", from: "replied" } } };
}
const MODEL_SCENES: readonly PhoneSceneState[] = ["phone-bot-model", "phone-bot-model-long", "phone-bot-model-older"];

/** This computer's bots in the 에이전트 tab's bot section: the default Hide bot and one with a reply not read. */
const PHONE_BOTS: PhoneBot[] = [
  { id: "hide", name: "Hide", default: true, look: null, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false },
  { id: "review", name: "리뷰봇", default: false, look: { animal: "cat", color: "coral" }, agent: "codex", model: null, effort: null, unread: true, turn: true, counts: { asking: 1, active: 0 }, more: false },
];

/** The review bot's question, asked 8 minutes ago, which stands in 내 차례 between the rows asked 5 and 11 minutes ago (operator 2026-12-07). */
function reviewAsk(): PhoneBotAsk {
  return { id: "desk:31:4", thread: 31, bot: "review", title: "릴리스 노트 초안 검토", since_unix_ms: Date.now() - 8 * 60_000, ask: { kind: "bot", line: "이 순서로 올려도 될까요?" } };
}

/** The scene names this component draws: the list, the device sheet, the missions tab and a mission (its decision with nothing to look at, or with Views linked to it), the PR tab and the 볼 것 tab with its viewers. */
export const PHONE_SCENES: readonly string[] = ["phone-connecting", "phone-add", "phone-list", "phone-agents-no-bots", "phone-gathered", "phone-add-hint", "phone-list-cut", "phone-devices", "phone-settings", "phone-settings-sheet", "phone-missions", "phone-missions-cut", "phone-mission", "phone-mission-views", "phone-mission-presets", "phone-mission-net", "phone-mission-net-parent", "phone-mission-net-old", ...PHONE_PR_SCENES, ...PHONE_LOOK_SCENES, "phone-leftover", "phone-conversation", "phone-conversation-rail", "phone-conversation-notices", "phone-bot-thread", "phone-bot-room", ...PHONE_TALK_SCENES, "phone-bot-model", "phone-bot-model-long", "phone-bot-model-older"];

/** The `-cut` states: a list hided cut to fit one relay message, with the line that counts what it left out. */
const CUT = { agents: 37, missions: 3 };

const noop = () => {};

/** `offline` draws the last content dimmed under the unreachable line (B45). */
export function MobilePhoneScene({ state, language, theme, scale, offline }: { state: PhoneSceneState; language: string; theme: string; scale: number; offline: boolean }) {
  // The gathered view's phone is paired with four computers besides this one (PRD device-connect-iroh B55, B62).
  const gatheredScene = state === "phone-gathered";
  const [ready] = useState(() => { seedPairedMac(gatheredScene); return true; });
  const devicesOpen = state === "phone-devices";
  const cut = state.endsWith("-cut");
  const look = (PHONE_LOOK_SCENES as readonly string[]).includes(state) ? (state as PhoneLookScene) : null;
  const leftover = state === "phone-leftover";
  const conversation = state === "phone-conversation" || state === "phone-conversation-rail" || state === "phone-conversation-notices";
  const talkScene = (PHONE_TALK_SCENES as readonly string[]).includes(state);
  const missionPage = state === "phone-mission" || state === "phone-mission-views" || state === "phone-mission-presets" || state.startsWith("phone-mission-net");
  // The safety net's card on the release mission (mission-144 E4): the core's choices, after a parent got it first, or an older core's.
  const net = state === "phone-mission-net" ? "choices" : state === "phone-mission-net-parent" ? "parent" : state === "phone-mission-net-old" ? "old" : undefined;
  // The presets page opens the mission of general steps of each preset (PRD node-presets B10).
  const opened = state === "phone-mission-presets" ? PRESETS_MISSION : RELEASE_MISSION;
  useFollowInterfaceLanguage(language);
  const { t } = useInterfaceTranslation();
  useLayoutEffect(() => {
    const before = usePhone.getState();
    // An ended agent is no longer in the list, which is what makes its detail say it ended (B28).
    const groups = look === "phone-look-ended" ? [] : look || leftover || conversation ? phoneLookGroups() : phoneGroups();
    const prs = phonePrs();
    const prKey = PR_PAGE[state] ?? null;
    const page = prKey ? prs.items.find((candidate) => candidate.key === prKey) ?? null : null;
    patch({
      screen: "app", connected: !offline, unreachable: offline, macName: PHONE_MAC, otherPhones: 0, groups, devices: phoneDevices(groups), childrenOpen: {}, foldsOpen: {}, listScope: "all", deviceConnect: gatheredScene,
      otherMachines: state === "phone-add-hint" ? ADD_HINT_MACHINES : [],
      detail: leftover ? phoneLeftoverDetail() : conversation ? phoneConversationDetail(language, state === "phone-conversation-notices" ? "notices" : state === "phone-conversation-rail") : look ? phoneLookDetail(look) : null,
      agentsOmitted: cut ? CUT.agents : 0,
      // The 에이전트 tab's bot section (mission-131): this computer's bots, none while Hide Bot is off.
      bots: state === "phone-agents-no-bots" ? null : { bots: PHONE_BOTS, rows: [], omitted: 0, asks: [reviewAsk()], unreadable: false },
      // The core's notice list: 내 차례's agents and the review bot's question, which the list stands among them by when each asked.
      notices: state === "phone-agents-no-bots" ? null : { omitted: 0, needs_you: (groups.find((group) => group.group === "needs_you")?.count ?? 0) + 1, items: [noticeItem("bot_thread_asks", { kind: "bot", device: "local", bot: "review", thread: 31 }, "needs_you")] },
      tab: state.startsWith("phone-mission") ? "missions" : state.startsWith("phone-pr") ? "prs" : "agents",
      settingsOpen: state.startsWith("phone-settings"),
      missions: phoneMissions({ views: state === "phone-mission-views", withPresets: state === "phone-mission-presets", net }), missionsFailed: false, missionsOmitted: cut ? CUT.missions : 0, missionOpen: missionPage ? opened : null,
      missionFolds: missionPage ? { [`done:${opened}`]: true } : {}, missionDrafts: {}, missionAnswer: null, missionAnswerError: null,
      prs, prOpen: prKey, prPending: null, prNotice: null, prDelegated: null,
      prConfirm: state === "phone-pr-merge" && page ? confirmOf(page, prHostOf(page, prs.projects)) : null,
      startCatalog: state === "phone-pr-delegate" ? CATALOG : null,
      prDelegate: state === "phone-pr-delegate" && page
        ? { key: page.key, prompt: "", edited: false, choice: { target: null, kind: null, model: undefined }, feedbackId: "gallery-feedback", pending: null, error: null }
        : null,
    });
    // The thread's row in the frame and its page already read at that row's revision, so the page reads nothing.
    if (state === "phone-bot-room") {
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: null, bots: { bots: [PHONE_BOT], rows: [BOT_ROW, WORKING_ROW], omitted: 0, asks: [], unreadable: false } });
    }
    if (talkScene) {
      const { bot, bots, talk: said, thread, notices } = phoneBotTalk(state === "phone-bot-talk-blocked");
      const missions = usePhone.getState().missions!;
      // The bot's automations (round-3): a card, a draft and a question at the foot, and the list's 자동화 tab.
      const auto = state.startsWith("phone-bot-auto") ? phoneBotAutomations(said) : null;
      const talk = auto?.talk ?? said;
      if (auto) patch({ automations: auto.automations, automationsZone: undefined, threadsOpen: state === "phone-bot-auto-list" });
      patch({
        tab: "agents", botOpen: bot.id, threadOpen: null, bots, notices, botTalk: talk, botPage: state === "phone-bot-talk-thread" ? thread : null, missions: [...missions, trailerMission(missions[0]!)],
        botDrafts: state === "phone-bot-talk-start" ? { [`start:${TALK}:${START_ITEM}`]: { text: "이 질문으로 영상 제목 세 개만 뽑아 줘. 평소 말투로." } } : state === "phone-bot-voice-filled" ? { [`bot:${bot.id}`]: { text: PHONE_FILLED } } : {},
      });
    }
    // The bot box's dictation and talk with the phone's own recognizer (mission-167), in place before the room draws.
    const voiceScene = PHONE_VOICE_SCENES.some((one) => one.state === state) ? phoneVoiceStandIn() : null;
    if (MODEL_SCENES.includes(state)) {
      const selection = { agent: "claude" as const, model: null, effort: null };
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: BOT_THREAD, bots: { bots: [{ ...PHONE_BOT, selection }], agents: BOT_AGENTS, rows: [BOT_ROW], omitted: 0, asks: [], unreadable: false }, botPage: { thread: BOT_THREAD, page: modelPage(state), state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false } });
    }
    if (state === "phone-bot-thread") {
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: BOT_THREAD, bots: { bots: [PHONE_BOT], rows: [BOT_ROW], omitted: 0, asks: [], unreadable: false }, botPage: { thread: BOT_THREAD, page: BOT_PAGE, state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false } });
    }
    // The feedback the core read for the hand-over, as the frame carries it.
    if (state === "phone-pr-delegate") patch({ prs: { ...prs, feedback: phoneFeedback("gallery-feedback") } });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", String(scale));
    return () => {
      voiceScene?.();
      usePhone.setState(before, true);
      document.documentElement.style.removeProperty("--interface-scale");
    };
  }, [state, theme, scale, look, leftover, conversation, language, offline, cut, opened, net]);
  return (
    <TooltipProvider>
      <div className={missionPage || state === "phone-prs" || state in PR_PAGE ? "h-screen w-full bg-background text-foreground" : "min-h-screen w-full bg-background text-foreground"} data-gallery-scene="mobile" data-scene-ready={ready ? "true" : undefined}>
        {state === "phone-bot-room" ? (
          <div className="flex h-screen flex-col">
            <BotRoom bot={PHONE_BOT} />
          </div>
        ) : talkScene ? <div className="flex h-screen flex-col"><TalkScene state={state as PhoneTalkScene} /></div> : state === "phone-bot-thread" || MODEL_SCENES.includes(state) ? (
          <div className="flex h-screen flex-col">
            <BotThread bot={PHONE_BOT} thread={BOT_THREAD} />
          </div>
        ) : state === "phone-connecting" ? <DeviceConnecting t={t} name={PHONE_MAC} error={null} onChoose={noop} /> : state === "phone-add" ? <AddScreen t={t} full={false} onBack={noop} onPair={noop} /> : look || leftover || conversation ? (
          <div className="h-screen">
            <Detail onBack={noop} />
          </div>
        ) : state === "phone-missions" || state === "phone-missions-cut" ? <MissionsScreen /> : missionPage ? <MissionDetail /> : state === "phone-prs" ? <PrsScreen /> : state in PR_PAGE ? <PrDetail /> : state.startsWith("phone-settings") ? <SettingsScreen openSheet={state === "phone-settings-sheet" ? "language" : null} onBack={noop} /> : gatheredScene ? <ListScreen hosted gathered={{ room: PHONE_ROOM, watch: gatheredWatch }} /> : <ListScreen hosted picker={{ room: PHONE_ROOM, open: devicesOpen }} />}
      </div>
    </TooltipProvider>
  );
}

/** The bot's room with its box's dictation or talk as the scene seeds it, seeded with the room so it holds after the box's first effects. */
function VoiceRoom({ bot, state }: { bot: PhoneBot; state: PhoneVoiceSceneState }) {
  const [now] = useState(() => Date.now());
  usePhoneVoiceScene(state, `phone:bot:${bot.id}`, now);
  return <BotRoom bot={bot} />;
}

/** One page of the bot, from what the scene put in the store. */
function TalkScene({ state }: { state: PhoneTalkScene }) {
  const bot = usePhone((s) => s.bots?.bots.find((one) => one.id === s.botOpen) ?? null);
  if (!bot) return null;
  switch (state) {
    case "phone-bot-talk":
    case "phone-bot-talk-blocked":
    case "phone-bot-auto":
      return <BotRoom bot={bot} />;
    case "phone-bot-voice":
    case "phone-bot-voice-listening":
    case "phone-bot-voice-filled":
    case "phone-bot-voice-denied":
    case "phone-bot-voice-off-device":
    case "phone-bot-voice-talk":
    case "phone-bot-voice-reading":
    case "phone-bot-voice-talk-off-device":
    case "phone-bot-voice-answering":
      return <VoiceRoom bot={bot} state={state} />;
    case "phone-bot-auto-list":
      return <BotThreadList bot={bot} tab="automations" />;
    case "phone-bot-talk-start":
      return <BotStart bot={bot} conversation={TALK} item={START_ITEM} />;
    case "phone-bot-talk-thread":
      return <BotThread bot={bot} thread={ASKING} />;
    case "phone-bot-talk-threads":
      return <BotThreadList bot={bot} />;
  }
}
