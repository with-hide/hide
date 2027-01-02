// The phone's list, device sheet, Settings tab and its language sheet, missions tab, mission page, PR tab, pull
// request page with its merge and hand-over sheets, and the 볼 것 tab with its
// viewers from production parts with invented rows (PRD mobile-companion-ui
// B1-B9, B10-B19, B28, B31-B44, doop final board F1, F2, F8, F9, F10 and
// F11). No socket.

import { useEffect, useLayoutEffect, useState, type ReactNode } from "react";
import { TooltipProvider } from "../components/ui/tooltip";
import { useFollowInterfaceLanguage, useInterfaceTranslation } from "../i18n/translator";
import { DeviceConnecting } from "../mobile/HostList";
import { AddScreen } from "../mobile/StartScreens";
import { ListScreen } from "../mobile/ListScreen";
import { StartSheet } from "../mobile/StartSheet";
import { SettingsScreen } from "../mobile/SettingsScreen";
import { TalkBots } from "../components/desk/bot-talk";
import { CALLED_SCENES, calledMoment, type CalledScene } from "./calledBotData";
import { PHONE_TALK_BOTS } from "../mobile/botDesk";
import { AutomationDetail } from "../mobile/AutomationDetail";
import { BotRoom } from "../mobile/BotRoom";
import { BotStart, BotThread } from "../mobile/BotThread";
import { BotThreadList } from "../mobile/BotThreadList";
import { Detail } from "../mobile/Detail";
import { MissionDetail } from "../mobile/MissionDetail";
import { MissionsScreen } from "../mobile/MissionsScreen";
import { PrDetail } from "../mobile/PrDetail";
import { PrFilePage } from "../mobile/PrFilePage";
import { PrsScreen } from "../mobile/PrsScreen";
import { confirmOf, prHostOf } from "../mobile/prModel";
import type { PhoneBot, PhoneBotAsk, PhoneThreadPage, PhoneThreadRow, StartCatalog } from "../mobile/protocol";
import type { DeskAgent, DeskItem, DeskThreadRow } from "../snapshot";
import { oneThreadRuns } from "./BotAutomationScene";
import { DEVICE_BOT_MOMENTS, deviceMoment } from "./deviceBotData";
import { noticeItem } from "../noticeStandIn";
import type { Away } from "../mobile/link";
import { NO_CHOICE } from "../mobile/start";
import { REPLY_BAR, START_BOX, type ComposerFile, type LeftOut } from "../mobile/uploads";
import { sampleShot } from "../components/sample-shot";
import { patch, usePhone, type BotDraft, type BotPage } from "../mobile/store";
import { followVisualViewport } from "../mobile/viewport";
import "../mobile/mobile.css";
import { PhonePartsScene } from "./PhonePartsScene";
import { FLOW_MISSIONS, PRESETS_MISSION, RELEASE_MISSION, phoneMissions, type PhoneFlowScene } from "./mobilePhoneMissionsData";
import { AGENT_PR, FAILED_PR, PR_FILE, READY_PR, phoneFeedback, phonePrRead, phonePrs } from "./mobilePhonePrsData";
import { ASKING, START_ITEM, TALK, phoneBotAutomations, phoneBotTalk, trailerMission } from "./mobilePhoneBotData";
import { PHONE_FILLED, PHONE_VOICE_SCENES, phoneVoiceStandIn, usePhoneVoiceScene, type PhoneVoiceSceneState } from "./voiceScene";
import { ADD_HINT_MACHINES, PHONE_LOOK_SCENES, PHONE_MAC, PHONE_ROOM, gatheredWatch, phoneDevices, phoneGroups, phoneConversationDetail, phoneLeftoverDetail, phoneTerminalDetail, phoneLookDetail, phoneLookGroups, phoneRoomDetail, phoneRoomGroups, phoneSent, withFilesAgain, atWork, phoneUsage, seedPairedMac, type PhoneLookScene } from "./mobilePhoneSceneData";
import { agentPlace } from "../mobile/sentWords";

/** The start sheet: its words alone, with files going up beside them, where a file cannot go, and listening. */
/** Words just sent, which the computer does not show yet (mission-186): to a session at rest, to one at work, and to a bot's thread; then said with no link, and waiting for the person once it is back. */
const PHONE_SENT_SCENES = ["phone-sent", "phone-sent-waits", "phone-bot-sent", "phone-kept", "phone-kept-files", "phone-kept-files-up", "phone-kept-asks", "phone-bot-kept-asks", "phone-bot-kept-files-up"] as const;
type PhoneSentScene = (typeof PHONE_SENT_SCENES)[number];
/** Files on a reply's box: going up again after a lost link, and stopped after the third; refused by the computer, past the message's 40 MB, and photos of a kind the phone cannot draw. */
const PHONE_FILES_SCENES = ["phone-files-again", "phone-files-cut", "phone-files-refused", "phone-files-too-much", "phone-files-heic"] as const;
type PhoneFilesScene = (typeof PHONE_FILES_SCENES)[number];
const PHONE_START_SCENES = ["phone-start", "phone-start-no-list", "phone-start-files", "phone-start-no-files", "phone-start-voice"] as const;
type PhoneStartScene = (typeof PHONE_START_SCENES)[number];

export type PhoneSceneState = "phone-parts" | "phone-ask" | "phone-asks" | "phone-automation" | "phone-automation-asking" | "phone-connecting" | "phone-add" | "phone-list" | "phone-agents-no-bots" | "phone-gathered" | "phone-gathered-devices" | "phone-add-hint" | "phone-list-cut" | "phone-devices" | PhoneStartScene | "phone-settings" | "phone-settings-sheet" | "phone-missions" | "phone-missions-cut" | "phone-mission" | "phone-mission-views" | "phone-mission-presets" | "phone-mission-net" | "phone-mission-net-parent" | "phone-mission-net-old" | PhoneFlowScene | PhonePrScene | PhoneLookScene | "phone-leftover" | "phone-room" | "phone-room-asks" | "phone-room-asks-open" | "phone-room-running" | PhoneSentScene | PhoneFilesScene | "phone-conversation" | "phone-conversation-rail" | "phone-conversation-voice" | "phone-conversation-notices" | "phone-conversation-new" | "phone-find" | "phone-keys" | "phone-bot-thread" | "phone-bot-queued" | "phone-bot-room" | PhoneTalkScene | "phone-bot-model" | "phone-bot-model-long" | "phone-bot-model-older" | "phone-bot-model-sheet" | BotToBotPhoneScene | DevicePhoneScene | CalledPhoneScene;

/** A bot's lasting conversation (drawings 14-1 to 14-5): the conversation, a new thread written from a message, a thread that asks, its threads, and its box while its agent is signed out. */
const PHONE_TALK_SCENES = ["phone-bot-talk", "phone-bot-talk-new", "phone-bot-talk-start", "phone-bot-talk-thread", "phone-bot-talk-threads", "phone-bot-talk-blocked", "phone-bot-auto", "phone-bot-auto-list", ...PHONE_VOICE_SCENES.map((one) => one.state)] as const;
type PhoneTalkScene = (typeof PHONE_TALK_SCENES)[number];

/** The pull request tab's own scenes: the list, a page, the merge confirmation and the hand-over sheet. */
const PHONE_PR_SCENES = ["phone-prs", "phone-pr", "phone-pr-agent", "phone-pr-merge", "phone-pr-delegate", "phone-pr-file", "phone-pr-file-cut", "phone-pr-file-left-out"] as const;
type PhonePrScene = (typeof PHONE_PR_SCENES)[number];

/** The pull request a page state opens: the failing one for the hand-over, the one an agent works on for its row, else the one that can merge. */
const PR_PAGE: Partial<Record<PhoneSceneState, string>> = { "phone-pr": READY_PR, "phone-pr-agent": AGENT_PR, "phone-pr-merge": READY_PR, "phone-pr-delegate": FAILED_PR, "phone-pr-file": READY_PR, "phone-pr-file-cut": READY_PR, "phone-pr-file-left-out": READY_PR };

/** The core's own start catalog for a hand-over: the kind and model the desktop remembered. */
/** What a computer sends of its agents' lists: the names its own picker shows, and what a start that names none runs. */
const CLAUDE_LIST = {
  models: ["opus", "fable", "sonnet", "haiku"],
  model_labels: { opus: "Opus 5.6", fable: "Fable 5.2", sonnet: "Sonnet 5.6", haiku: "Haiku 5.5" },
  cli_default_model: "opus",
  model_efforts: { opus: { default: "xhigh" }, fable: { default: "xhigh" }, sonnet: { default: "high" }, haiku: { default: "medium" } },
};
const START_LISTS: NonNullable<StartCatalog["agents"]> = [
  { agent: "claude-code", device_id: null, state: "ready", ...CLAUDE_LIST, profile_models: [{ profile: "회사", ...CLAUDE_LIST }] },
  { agent: "codex", device_id: null, state: "ready", models: ["gpt-6-luna", "gpt-5.6-luna"], cli_default_model: "gpt-6-luna", model_efforts: { "gpt-6-luna": { default: "medium" }, "gpt-5.6-luna": { default: "low" } }, profile_models: [] },
];
const CATALOG = {
  targets: [],
  core_platform: "macos aarch64",
  kinds: [{ id: "claude", models: ["opus", "sonnet"], efforts: ["low", "medium", "high", "xhigh", "max"] }, { id: "codex", models: ["gpt-6-luna"], efforts: ["minimal", "low", "medium", "high", "xhigh", "max", "ultra", "persistent"] }],
  agents: START_LISTS,
  remembered: { kind: "claude", models: {} },
};

/** The start sheet's (`phone-start`): a project whose machine lists a second Claude account, which its starts run in. */
const START_CATALOG: StartCatalog = { ...CATALOG, targets: [{ id: "c1", device_id: "local", place: "shop-api · main", project: "shop-api", project_id: "p1", branch: "main", main: true, device_label: null, connected: true, files: true, profiles: { claude: "회사" } }] };
/** An agent with no model list, whose page takes a typed name. */
const NO_LIST_CATALOG: StartCatalog = { ...START_CATALOG, kinds: [...START_CATALOG.kinds, { id: "hermes", models: [], efforts: ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"] }], remembered: { ...START_CATALOG.remembered, kind: "hermes" } };
/** A machine whose node dials this computer, which takes no file from a phone. */
const NO_FILES_CATALOG: StartCatalog = { ...START_CATALOG, targets: [{ ...START_CATALOG.targets[0]!, id: "c2", device_id: "studio", device_label: "studio", files: false, profiles: undefined }] };
const START_TEXT = "이 화면처럼 정산표를 보여 줘. 엑셀 칸 이름은 그대로 써 줘.";
/** What stands on the start sheet: two photos in and a sheet still going up. */
const startFiles = (): ComposerFile[] => [
  { id: "s1", box: START_BOX, name: "IMG_2041.jpg", size: 1_258_291, kind: "photo", thumb: sampleShot(), state: "ready", sent: 1_258_291, reason: null },
  { id: "s2", box: START_BOX, name: "정산표.xlsx", size: 86_016, kind: "file", thumb: null, state: "uploading", sent: 48_000, reason: null },
];

/** Three files on the reply bar of `PHONE_FILES_SCENES`: in, or two of them going up again, stopped or refused, each with its own reason. */
const replyFiles = (state: string): ComposerFile[] =>
  ["IMG_2041.jpg", "IMG_2042.jpg", "test.log"].map((name, at) => {
    const photo = name.endsWith(".jpg");
    const file: ComposerFile = { id: `r${at}`, box: REPLY_BAR, name, size: 1_258_291, kind: photo ? "photo" : "file", thumb: photo ? sampleShot() : null, state: "ready", sent: 1_258_291, reason: null };
    if (at > 0 && state === "phone-files-again") return { ...file, state: "uploading", sent: at === 1 ? 500_000 : 0, lost: "again" };
    if (at > 0 && state === "phone-files-cut") return { ...file, state: "failed", sent: 0, reason: "cut" };
    return state === "phone-files-refused" && at > 0 ? { ...file, state: "failed", sent: 0, reason: at === 1 ? "stage_failed" : "staging_full" } : file;
  });
/** What the last pick left out there. */
const replyLeftOut = (state: string): Record<string, LeftOut[]> => {
  const kind = state === "phone-files-too-much" ? "too_much" : state === "phone-files-heic" ? "photo_kind" : null;
  const names = kind === "too_much" ? ["녹화.mp4", "정산표.xlsx"] : ["IMG_0042.HEIC"];
  return kind ? { [REPLY_BAR]: [{ kind, files: names.map((name) => ({ name, size: 0 })) }] } : {};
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
 * its bar says `Opus 5.5` by the desktop's rule, the records' `claude-opus-5-5` read as the entry that runs as it;
 * `phone-bot-model-long` a model no entry runs as, which reads as written and is cut on one line; `phone-bot-model-older`
 * a computer that sends no choice, whose bar says the pick or the agent's name alone; `phone-bot-model-sheet` its chip pressed open.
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
const MODEL_SCENES: readonly PhoneSceneState[] = ["phone-bot-model", "phone-bot-model-long", "phone-bot-model-older", "phone-bot-model-sheet"];

/**
 * Bots talking to bots on the phone (PRD bot-to-bot-talk 3, 4), drawn by the desktop's rules: Hide called 마케팅 in thread 147
 * and their talk concluded (`phone-bot-to-bot`), the count used up with Hide's question and `3번 더` (`phone-bot-to-bot-out`),
 * and the box's `@` listing three of five bots under `5개 모두 보기`, a third dimmed in a thread two hold (`phone-bot-to-bot-at`).
 */
const BOT_TO_BOT_PHONE = ["phone-bot-to-bot", "phone-bot-to-bot-out", "phone-bot-to-bot-at"] as const;
type BotToBotPhoneScene = (typeof BOT_TO_BOT_PHONE)[number];
const TALK_BOTS: PhoneBot[] = [
  { id: "hide", name: "Hide", default: true, look: null, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false },
  { id: "mk", name: "마케팅", default: false, look: { animal: "fox", color: "slate" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, role: "영상, 공지, 블로그 글을 맡아요" },
  { id: "dev", name: "개발", default: false, look: { animal: "penguin", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, role: "코드, PR, 출시 점검을 맡아요" },
  { id: "research", name: "리서치", default: false, look: { animal: "otter", color: "coral" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, role: "경쟁 제품과 논문을 찾아 정리해요" },
  { id: "ship", name: "배포 점검", default: false, look: { animal: "rabbit", color: "lavender" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, role: "서명, 공증, 스토어 심사를 봐요" },
];
function talkPage(state: BotToBotPhoneScene): PhoneThreadPage {
  const out = state === "phone-bot-to-bot-out";
  const at = (minutes: number) => BOT_NOW - minutes * 60_000;
  const call = (id: number, by: string, to: string, n: number, text: string) => ({ kind: "user" as const, id, text, at_ms: at(10 - id), mentions: [], files: [], author: { kind: "bot" as const, id: by, name: TALK_BOTS.find((one) => one.id === by)!.name }, call: { to, n } });
  const row: PhoneThreadRow = {
    ...BOT_ROW, bot: "hide", number: 147, title: out ? "출시 전 점검" : "공지 문구 맞추기", lead: out ? "dev" : "mk", replies: 4, state: out ? "asking" : "done", mark: out ? "turn" : "done",
    participants: [{ bot: out ? "dev" : "mk", role: "lead", state: out ? "asking" : "done" }, { bot: "hide", role: "caller", state: "done" }],
    talk: out ? { used: 6, total: 6, expect: "이번에 같이 내도 되는지", out: true, more: true, starter: "hide", held: 3 } : { used: 3, total: 6, expect: "공지 문구 한 줄", ended: 5, starter: "hide" },
  };
  const items: PhoneThreadPage["items"] = out ? [
    call(1, "dev", "hide", 5, "윈도우 서명 인증서가 사흘 뒤에 끝나요. 다음 주에 따로 내는 게 안전해요. @Hide"),
    call(2, "hide", "dev", 6, "공지에 윈도우가 들어가 있어서 같이 나가야 해요. 오늘 갱신할 수 있나요? @개발"),
    { kind: "user", id: 3, text: "갱신은 사람이 해야 해서 오늘 되는지는 알 수 없어요. @Hide", at_ms: at(7), mentions: [], files: [], author: { kind: "bot", id: "dev", name: "개발" } },
    { kind: "ask", id: 4, question: "윈도우 빌드를 이번에 같이 낼까요?", choices: ["다음 주에 따로 내기", "갱신하고 같이 내기"], session: null, at_ms: at(6), answer: null, replaced: false },
  ] : [
    call(1, "hide", "mk", 1, "@마케팅 1.6 공지 문구 한 줄 써 줘."),
    { kind: "reply", id: 2, agent: "claude", text: "두 가지 써 봤어요. ① “봇이 봇을 부르고, 받아쓰기는 두 배 빨라졌어요.”", at_ms: at(8), state: "done", sessions: [], missions: [] },
    call(3, "mk", "hide", 2, "@Hide 어느 쪽이 나아요?"),
    call(4, "hide", "mk", 3, "@마케팅 ①로 가되 조금 더 짧게요."),
    { kind: "reply", id: 5, agent: "claude", text: "확정했어요. “봇이 봇을 부르고, 받아쓰기는 두 배.”", at_ms: at(5), state: "done", sessions: [], missions: [] },
  ];
  return { row, head: { item: 100, text: "공지 문구를 맞춘다.", mentions: [], files: [], at_unix_ms: at(11), author: { kind: "bot", id: "hide", name: "Hide" } }, items, more: false, queued: [] };
}

/** A bot of another computer on the phone (PRD bot-other-device, frames 1-5): the desktop's moments, drawn from what the phone is sent of them. */
const DEVICE_PHONE = DEVICE_BOT_MOMENTS.map((moment) => `phone-${moment}` as const);
type DevicePhoneScene = (typeof DEVICE_PHONE)[number];
const isDevicePhone = (state: string): state is DevicePhoneScene => (DEVICE_PHONE as readonly string[]).includes(state);

/** The desktop's items as the phone's page carries them. */
function phoneItems(items: readonly DeskItem[]): PhoneThreadPage["items"] {
  return items.flatMap((item): PhoneThreadPage["items"] => {
    switch (item.kind) {
      case "user": return [{ kind: "user", id: item.id, text: item.text, at_ms: item.at_ms, mentions: [], files: [] }];
      case "reply": return [{ kind: "reply", id: item.id, agent: item.agent, text: item.text, at_ms: item.at_ms, state: item.state, sessions: [], missions: [], ...(item.bot ? { bot: item.bot } : {}), ...(item.automation_threads ? { automation_threads: [...item.automation_threads] } : {}) }];
      case "ask": return [{ kind: "ask", id: item.id, question: item.question, choices: item.choices, session: null, at_ms: item.at_ms, answer: null, replaced: false, ...(item.bot ? { bot: item.bot } : {}), ...(item.lost ? { lost: item.lost } : {}) }];
      case "approval": return [{ kind: "approval", id: item.id, card: item.card, command: item.command, state: item.state, options: item.options, ...(item.folder ? { folder: item.folder } : {}), ...(item.bot ? { bot: item.bot } : {}) }];
      case "notice": return [{ kind: "notice", id: item.id, notice: item.notice, agent: item.agent, ...(item.detail ? { detail: item.detail } : {}), ...(item.bot ? { bot: item.bot } : {}) }];
      default: return [];
    }
  });
}

/** What the store holds in a scene of a bot of another computer. */
function devicePhoneState(state: DevicePhoneScene) {
  const moment = state.slice("phone-".length) as (typeof DEVICE_BOT_MOMENTS)[number];
  const held = deviceMoment(moment === "device-call" ? "device-answer" : moment, BOT_NOW);
  const { summary, ...own } = held.row;
  const thread = moment === "device-call" ? null : held.number;
  const row: PhoneThreadRow = { ...BOT_ROW, bot: "hide", number: held.number, title: held.title, at_unix_ms: held.at, last_at_unix_ms: held.at, line: summary ? { kind: "text", text: summary } : null, ...own };
  const page: PhoneThreadPage = { row, head: { item: 1, text: held.said, mentions: [], files: [], at_unix_ms: held.at }, items: phoneItems(held.items), more: false, queued: [], selection: { agent: "claude", model: "sonnet", effort: "medium" } };
  const asks: PhoneBotAsk[] = held.ask ? [{ ...held.ask, id: held.ask.id.replace("desk:0:", `desk:${held.number}:`), thread: held.number, bot: "hide", title: held.title }] : [];
  const talk = 4_503_599_627_370_498;
  const lasting: PhoneThreadRow = { ...BOT_ROW, bot: "hide", number: talk, title: "Hide", source: "conversation" };
  const room: BotPage = { thread: talk, page: { row: lasting, head: { item: 1, text: "1.6 변경 내역 정리해 줘.", mentions: [], files: [], at_unix_ms: held.at }, items: phoneItems([{ kind: "reply", id: 2, agent: "claude", text: "정리했어요. 어젯밤 빌드 결과만 확인하면 돼요.", at_ms: held.at, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }]), more: false, queued: [] }, state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false };
  return {
    tab: "agents" as const, botOpen: "hide", threadOpen: thread, botTalks: true, botApprovals: true,
    bots: { bots: [{ ...TALK_BOTS[0]!, conversation: { number: talk, rev: 1, row: lasting } }, TALK_BOTS[1]!], agents: BOT_AGENTS, rows: thread === null ? [] : [row], omitted: 0, asks: held.read ? [] : asks, resting: held.read ? asks : [], unreadable: false, device_bots: held.row.device_bots },
    botTalk: room,
    botPage: thread === null ? null : { thread, page, state: "ok" as const, stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false },
    botDrafts: (moment === "device-call" ? { "bot:hide": { text: "@" } } : {}) as Record<string, BotDraft>,
  };
}

/** A bot called with `@` in Hide's room answering there (`calledBotData.ts`), from what the phone is sent of the desktop's moments. */
const CALLED_PHONE = CALLED_SCENES.map((scene) => `phone-${scene.state}` as const);
type CalledPhoneScene = (typeof CALLED_PHONE)[number];
const isCalledPhone = (state: string): state is CalledPhoneScene => (CALLED_PHONE as readonly string[]).includes(state);

function calledPhoneState(state: CalledPhoneScene) {
  const talk = 4_503_599_627_370_498;
  const held = calledMoment(state.slice("phone-".length) as CalledScene, BOT_NOW, talk, (number, title, at, extra) => ({ ...BOT_ROW, bot: "hide", number, title, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: at, unread: false, mark: "quiet", ...extra }) as unknown as DeskThreadRow);
  const rows = held.rows.map((row) => ({ ...row, line: row.summary ? { kind: "text" as const, text: row.summary } : null }) as unknown as PhoneThreadRow);
  const lasting: PhoneThreadRow = { ...BOT_ROW, bot: "hide", number: talk, title: "Hide", source: "conversation", unread: false, mark: "quiet" };
  const [first, ...items] = phoneItems(held.items);
  if (first?.kind !== "user") throw new Error("a called scene starts with the operator's words");
  const asks: PhoneBotAsk[] = state === "phone-called-asking" ? [{ id: "desk:144:9", thread: 144, bot: "hide", asker: "marketing", title: "공지 한 줄", since_unix_ms: BOT_NOW - 420_000, ask: { kind: "bot", line: "누구 보라고 쓸까요?" } }] : [];
  const named = TALK_BOTS.slice(0, 3).map((bot) => (bot.id === "mk" ? { ...bot, id: "marketing" } : bot));
  return {
    tab: "agents" as const, botOpen: "hide", threadOpen: null, botTalks: true,
    bots: { bots: [{ ...named[0]!, conversation: { number: talk, rev: 1, row: lasting } }, ...named.slice(1)], agents: BOT_AGENTS, rows, omitted: 0, asks, resting: [], unreadable: false, device_bots: held.devices },
    botTalk: { thread: talk, page: { row: lasting, head: { item: first.id, text: first.text, mentions: [], files: [], at_unix_ms: first.at_ms }, items, more: false, queued: [] }, state: "ok" as const, stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false },
    botPage: null, threadBots: 5, botDrafts: (held.draft ? { "bot:hide": held.draft } : {}) as Record<string, BotDraft>,
  };
}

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
export const PHONE_SCENES: readonly string[] = ["phone-parts", "phone-ask", "phone-asks", "phone-automation", "phone-automation-asking", "phone-connecting", "phone-add", "phone-list", "phone-agents-no-bots", "phone-gathered", "phone-gathered-devices", "phone-add-hint", "phone-list-cut", "phone-devices", ...PHONE_START_SCENES, "phone-settings", "phone-settings-sheet", "phone-missions", "phone-missions-cut", "phone-mission", "phone-mission-views", "phone-mission-presets", "phone-mission-net", "phone-mission-net-parent", "phone-mission-net-old", ...Object.keys(FLOW_MISSIONS), ...PHONE_PR_SCENES, ...PHONE_LOOK_SCENES, "phone-leftover", "phone-room", "phone-room-asks", "phone-room-asks-open", "phone-room-running", ...PHONE_SENT_SCENES, ...PHONE_FILES_SCENES, "phone-conversation", "phone-conversation-rail", "phone-conversation-voice", "phone-conversation-notices", "phone-conversation-new", "phone-find", "phone-keys", "phone-bot-thread", "phone-bot-queued", "phone-bot-room", ...PHONE_TALK_SCENES, "phone-bot-model", "phone-bot-model-long", "phone-bot-model-older", "phone-bot-model-sheet", ...BOT_TO_BOT_PHONE, ...DEVICE_PHONE, ...CALLED_PHONE];

/** The `-cut` states: a list hided cut to fit one relay message, with the line that counts what it left out. */
const CUT = { agents: 37, missions: 3 };

const noop = () => {};

/** The steps of a lost connection a scene is drawn at (`&link=`). */
export const PHONE_LINKS: readonly Away[] = ["retrying", "reconnecting", "unreachable"];

/** `link` draws the last content while the computer is out of reach: `retrying` with the dot beside the title alone, the other two dimmed under their line (`link.ts`). */
export function MobilePhoneScene({ state, language, theme, scale, link }: { state: PhoneSceneState; language: string; theme: string; scale: number; link: "connected" | Away }) {
  // The gathered view's phone is paired with four computers besides this one (PRD device-connect-iroh B55, B62).
  const gatheredScene = state === "phone-gathered" || state === "phone-gathered-devices";
  const [ready] = useState(() => { seedPairedMac(gatheredScene); return true; });
  const devicesOpen = state === "phone-devices" || state === "phone-gathered-devices";
  const cut = state.endsWith("-cut");
  const look = (PHONE_LOOK_SCENES as readonly string[]).includes(state) ? (state as PhoneLookScene) : null;
  const leftover = state === "phone-leftover";
  // What the session asked over its reply bar: one question, or three of which one is long and one the conversation no longer holds.
  const asks = state === "phone-ask" ? 1 : state === "phone-asks" ? 3 : 0;
  // Something of every kind over the box: a question, three, or none.
  const roomAsks = state === "phone-room" ? 1 : state === "phone-room-asks" || state === "phone-room-asks-open" ? 3 : state === "phone-room-running" ? 0 : null;
  const boxed = (PHONE_FILES_SCENES as readonly string[]).includes(state);
  const conversation = roomAsks !== null || state === "phone-conversation" || state === "phone-conversation-rail" || state === "phone-conversation-voice" || state === "phone-conversation-notices" || state === "phone-conversation-new" || state === "phone-find" || state === "phone-keys" || state === "phone-sent" || state === "phone-sent-waits" || state.startsWith("phone-kept") || boxed || asks > 0;
  const starting = (PHONE_START_SCENES as readonly string[]).includes(state);
  const talkScene = (PHONE_TALK_SCENES as readonly string[]).includes(state);
  const flow = state in FLOW_MISSIONS ? FLOW_MISSIONS[state as PhoneFlowScene] : null;
  const missionPage = flow !== null || state === "phone-mission" || state === "phone-mission-views" || state === "phone-mission-presets" || state.startsWith("phone-mission-net");
  // The safety net's card on the release mission (mission-144 E4): the core's choices, after a parent got it first, or an older core's.
  const net = state === "phone-mission-net" ? "choices" : state === "phone-mission-net-parent" ? "parent" : state === "phone-mission-net-old" ? "old" : undefined;
  // The presets page opens the mission of general steps of each preset (PRD node-presets B10).
  const opened = flow ?? (state === "phone-mission-presets" ? PRESETS_MISSION : RELEASE_MISSION);
  useFollowInterfaceLanguage(language);
  const { t } = useInterfaceTranslation();
  useLayoutEffect(() => {
    const before = usePhone.getState();
    // An ended agent is no longer in the list, which is what makes its detail say it ended (B28).
    const groups = look === "phone-look-ended" ? [] : roomAsks !== null ? phoneRoomGroups(roomAsks) : look || leftover || conversation ? phoneLookGroups(asks) : phoneGroups();
    const prs = phonePrs();
    const prKey = PR_PAGE[state] ?? null;
    const page = prKey ? prs.items.find((candidate) => candidate.key === prKey) ?? null : null;
    patch({
      screen: "app", room: PHONE_ROOM, connected: link === "connected", ...(link === "connected" ? {} : { away: link }), macName: PHONE_MAC, groups, devices: phoneDevices(groups), childrenOpen: {}, foldsOpen: {}, listScope: "all", deviceConnect: gatheredScene,
      otherMachines: state === "phone-add-hint" ? ADD_HINT_MACHINES : [],
      detail: roomAsks !== null ? phoneRoomDetail() : leftover ? phoneLeftoverDetail() : conversation ? state === "phone-keys" ? phoneTerminalDetail() : phoneConversationDetail(language, state === "phone-conversation-notices" ? "notices" : state === "phone-conversation-new" ? "new" : state === "phone-conversation-rail" || state === "phone-find") : look ? phoneLookDetail(look) : null,
      agentsOmitted: cut ? CUT.agents : 0,
      // The head's usage rings; one state stands for a computer that sends no usage.
      usage: state === "phone-agents-no-bots" ? null : phoneUsage(),
      // The 에이전트 tab's bot section (mission-131): this computer's bots, none while Hide Bot is off.
      bots: state === "phone-agents-no-bots" ? null : { bots: PHONE_BOTS, rows: [], omitted: 0, asks: [reviewAsk()], unreadable: false },
      // The core's notice list: 내 차례's agents and the review bot's question, which the list stands among them by when each asked.
      notices: state === "phone-agents-no-bots" ? null : { omitted: 0, needs_you: (groups.find((group) => group.group === "needs_you")?.count ?? 0) + 1, items: [noticeItem("bot_thread_asks", { kind: "bot", device: "local", bot: "review", thread: 31 }, "needs_you")] },
      // The magnifier in a conversation's head, and the keys over the terminal with Ctrl and Alt.
      sessionAskFolds: asks > 0 || roomAsks !== null, finds: state === "phone-find" || roomAsks !== null, terminalKeys: state === "phone-keys", terminalChords: state === "phone-keys",
      tab: state.startsWith("phone-mission") ? "missions" : state.startsWith("phone-pr") ? "prs" : "agents",
      settingsOpen: state.startsWith("phone-settings"),
      missions: phoneMissions({ views: state === "phone-mission-views", withPresets: state === "phone-mission-presets", withFlows: flow !== null, net }).map((one) => (roomAsks !== null && one.id === RELEASE_MISSION ? { ...one, title: "결제 정리", conductor: { ...one.conductor, agent: { device_id: "local", pane_id: "w2" } } } : one)), missionsFailed: false, missionsOmitted: cut ? CUT.missions : 0, missionOpen: missionPage ? opened : null,
      missionFolds: missionPage ? { [`done:${opened}`]: true } : {}, missionDrafts: {}, missionAnswer: null, missionAnswerError: null,
      prs, prOpen: prKey, prFiles: true, prFile: state.startsWith("phone-pr-file") ? PR_FILE : null, prRead: state.startsWith("phone-pr-file") ? phonePrRead(state) : null, prPending: null, prNotice: null, prDelegated: null,
      prConfirm: state === "phone-pr-merge" && page ? confirmOf(page, prHostOf(page, prs.projects)) : null,
      startCatalog: state === "phone-pr-delegate" ? CATALOG : state === "phone-start-no-files" ? NO_FILES_CATALOG : state === "phone-start-no-list" ? NO_LIST_CATALOG : starting ? START_CATALOG : null,
      takesFiles: starting || conversation, files: state === "phone-start-files" ? startFiles() : boxed ? replyFiles(state) : [], fileNotices: replyLeftOut(state),
      ...(starting ? { startSheet: { ...before.startSheet, open: true, text: state === "phone-start-files" ? START_TEXT : "" } } : {}),
      prDelegate: state === "phone-pr-delegate" && page
        ? { key: page.key, prompt: "", edited: false, choice: NO_CHOICE, feedbackId: "gallery-feedback", pending: null, error: null }
        : null,
    });
    // The thread's row in the frame and its page already read at that row's revision, so the page reads nothing.
    // A bot's automation whose runs share one thread and ended each its own way.
    if (state.startsWith("phone-automation")) {
      const asking = state === "phone-automation-asking";
      const now = Date.now();
      patch({ automations: [{ id: "inflearn", name: "인프런 질문 확인", bot: PHONE_BOT.id, schedule: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: now + 15 * 3_600_000, running: asking, unseen: 0, records: oneThreadRuns(now, PHONE_BOT.id, asking).map((run) => ({ ...run, unseen: false })) }], automationOpen: "inflearn", automationsZone: undefined, bots: { bots: [PHONE_BOT], rows: [], omitted: 0, asks: [], unreadable: false } });
    }
    if (state === "phone-bot-room") {
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: null, bots: { bots: [PHONE_BOT], rows: [BOT_ROW, WORKING_ROW], omitted: 0, asks: [], unreadable: false } });
    }
    if (talkScene) {
      const { bot, bots, talk: said, thread, notices } = phoneBotTalk(state === "phone-bot-talk-blocked");
      const missions = usePhone.getState().missions!;
      // The bot's automations (round-3): a card, a draft and a question at the foot, and the list's 자동화 tab.
      const auto = state.startsWith("phone-bot-auto") ? phoneBotAutomations(said) : null;
      // The bot's last reply came since it was last in sight.
      const [seen, came] = said.page!.items.filter((item) => item.kind === "reply").slice(-2);
      const talk = auto?.talk ?? (state === "phone-bot-talk-new" ? { ...said, fresh: { after: seen!.id, upTo: came!.id } } : said);
      if (auto) patch({ askFolds: true, automations: auto.automations, automationsZone: undefined, threadsOpen: state === "phone-bot-auto-list" });
      patch({
        tab: "agents", botOpen: bot.id, threadOpen: null, bots, notices, botTalk: talk, botPage: state === "phone-bot-talk-thread" ? thread : null, missions: [...missions, trailerMission(missions[0]!)],
        botDrafts: state === "phone-bot-talk-start" ? { [`start:${TALK}:${START_ITEM}`]: { text: "이 질문으로 영상 제목 세 개만 뽑아 줘. 평소 말투로." } } : state === "phone-bot-voice-filled" ? { [`bot:${bot.id}`]: { text: PHONE_FILLED } } : {},
      });
    }
    // The bot box's dictation and talk with the phone's own recognizer (mission-167), in place before the room draws.
    const voiceScene = PHONE_VOICE_SCENES.some((one) => one.state === state) || starting || conversation ? phoneVoiceStandIn() : null;
    if (MODEL_SCENES.includes(state)) {
      const selection = { agent: "claude" as const, model: null, effort: null };
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: BOT_THREAD, bots: { bots: [{ ...PHONE_BOT, selection }], agents: BOT_AGENTS, rows: [BOT_ROW], omitted: 0, asks: [], unreadable: false }, botPage: { thread: BOT_THREAD, page: modelPage(state), state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false } });
    }
    if ((BOT_TO_BOT_PHONE as readonly string[]).includes(state)) {
      const page = talkPage(state as BotToBotPhoneScene);
      const at = state === "phone-bot-to-bot-at";
      const guest = at ? { ...page.row, lead: undefined, participants: [{ bot: "hide", role: "lead" as const, state: "done" as const }, { bot: "mk", role: "guest" as const, state: "done" as const }], talk: undefined } : page.row;
      // In Hide's thread 마케팅 is the guest: its replies carry its id, as the core places a guest's.
      const items = at ? page.items.map((item) => (item.kind === "reply" ? { ...item, bot: "mk" } : item)) : page.items;
      patch({
        tab: "agents", botOpen: "hide", threadOpen: 147, botTalks: true, bots: { bots: TALK_BOTS, rows: [guest], omitted: 0, asks: [], unreadable: false },
        botPage: { thread: 147, page: { ...page, row: guest, items }, state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false },
        ...(state === "phone-bot-to-bot-at" ? { botDrafts: { "thread:147": { text: "@" } } } : {}),
      });
    }
    if (isDevicePhone(state)) patch(devicePhoneState(state));
    if (isCalledPhone(state)) patch(calledPhoneState(state));
    if (state === "phone-bot-thread" || state === "phone-bot-queued") {
      // Words written while the bot works, ■ beside send: one the running turn can take now, one on its way to it.
      const queued = state === "phone-bot-queued";
      const row: PhoneThreadRow = queued ? { ...BOT_ROW, state: "thinking", mark: "going", answering: true } : BOT_ROW;
      const page: PhoneThreadPage = queued ? { ...BOT_PAGE, row, queued: [{ id: 3, text: "아, 폰 쪽만 돌려", deliverable: true }, { id: 4, text: "끝나면 요약해 줘", delivering: true }] } : BOT_PAGE;
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: BOT_THREAD, botStops: queued, bots: { bots: [PHONE_BOT], rows: [row], omitted: 0, asks: [], unreadable: false }, botPage: { thread: BOT_THREAD, page, state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false } });
    }
    if (state === "phone-kept" || state === "phone-kept-asks") {
      const { groups: listed, detail } = usePhone.getState();
      patch({ ...phoneSent(agentPlace(detail!.key), language, false, state === "phone-kept" ? "later" : "asks"), groups: atWork(listed!, false), ...(state === "phone-kept" ? { connected: false, away: "reconnecting" as const } : {}) });
    }
    if (state === "phone-kept-files" || state === "phone-kept-files-up") {
      const { groups: listed, detail } = usePhone.getState();
      const linked = state === "phone-kept-files-up";
      patch({ ...withFilesAgain(phoneSent(agentPlace(detail!.key), language, false, "later"), sampleShot(), linked), groups: atWork(listed!, false), ...(linked ? {} : { connected: false, away: "reconnecting" as const }) });
    }
    if (state === "phone-sent" || state === "phone-sent-waits") {
      const { groups: listed, detail } = usePhone.getState();
      const waits = state === "phone-sent-waits";
      patch({ ...phoneSent(agentPlace(detail!.key), language, waits), groups: atWork(listed!, waits), queues: true, detail: { ...detail!, queue: waits ? { state: "waiting", max: 8, full: false, lines: [{ id: 1, text: language === "ko" ? "문서도 같이 고쳐 줘" : "Fix the docs too", files: [], sending: false }] } : null } });
    }
    if (state === "phone-bot-sent" || state === "phone-bot-kept-asks" || state === "phone-bot-kept-files-up") {
      const said = phoneSent(`thread:${BOT_THREAD}`, language, false, state === "phone-bot-sent" ? undefined : "asks");
      patch({ tab: "agents", botOpen: PHONE_BOT.id, threadOpen: BOT_THREAD, ...(state === "phone-bot-kept-files-up" ? withFilesAgain(said, sampleShot(), true) : said), bots: { bots: [PHONE_BOT], rows: [BOT_ROW], omitted: 0, asks: [], unreadable: false }, botPage: { thread: BOT_THREAD, page: BOT_PAGE, state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false } });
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
  }, [state, theme, scale, look, leftover, conversation, roomAsks, starting, language, link, cut, opened, flow, net]);
  // The page follows the screen the keyboard leaves, as the app's does (`main.tsx`), so a field entered here folds what stands over it.
  useEffect(() => followVisualViewport(), []);
  // The start sheet and an agent's reply field listening, as a bot's box does.
  const [now] = useState(() => Date.now());
  const replied = usePhone((s) => s.detail?.key ?? null);
  // Seeded once the box is drawn, whose first effects let go of what stood before it.
  const [drawn, setDrawn] = useState(false);
  useEffect(() => {
    const frame = requestAnimationFrame(() => setDrawn(true));
    return () => cancelAnimationFrame(frame);
  }, []);
  // What stands over the box opened by its press (`phone-room-asks-open`), and a bot's chip pressed open (`phone-bot-model-sheet`).
  const pressed = state === "phone-room-asks-open" ? "[data-tray-unfold]" : state === "phone-bot-model-sheet" ? '[data-desk-bar="agent"]' : null;
  useEffect(() => {
    if (drawn && pressed) document.querySelector<HTMLElement>(pressed)?.click();
  }, [drawn, pressed]);
  usePhoneVoiceScene(drawn && (state === "phone-start-voice" || state === "phone-conversation-voice") ? "phone-bot-voice-listening" : null, state === "phone-start-voice" ? "phone:start" : `phone:reply:${replied?.device_id}|${replied?.pane_id}`, now);
  return (
    <TooltipProvider>
      <TalkBots.Provider value={PHONE_TALK_BOTS}>
      <div className={missionPage || state === "phone-prs" || state in PR_PAGE ? "h-screen w-full bg-background text-foreground" : "min-h-screen w-full bg-background text-foreground"} data-gallery-scene="mobile" data-scene-ready={ready ? "true" : undefined}>
        {state === "phone-parts" ? <PhonePartsScene /> : state === "phone-bot-room" ? (
          <div className="flex h-screen flex-col">
            <BotRoom bot={PHONE_BOT} />
          </div>
        ) : talkScene ? <div className="flex h-screen flex-col"><TalkScene state={state as PhoneTalkScene} /></div> : (BOT_TO_BOT_PHONE as readonly string[]).includes(state) ? (
          <div className="flex h-screen flex-col">
            <BotThread bot={TALK_BOTS[0]!} thread={147} />
          </div>
        ) : isCalledPhone(state) ? (
          <div className="flex h-screen flex-col">
            <BotRoom bot={calledPhoneState(state).bots.bots[0]!} />
          </div>
        ) : isDevicePhone(state) ? (
          <div className="flex h-screen flex-col">
            {state === "phone-device-call" ? <BotRoom bot={devicePhoneState(state).bots.bots[0]!} /> : <BotThread bot={TALK_BOTS[0]!} thread={devicePhoneState(state).threadOpen!} />}
          </div>
        ) : state === "phone-bot-thread" || state === "phone-bot-queued" || state === "phone-bot-sent" || state.startsWith("phone-bot-kept") || MODEL_SCENES.includes(state) ? (
          <div className="flex h-screen flex-col">
            <BotThread bot={PHONE_BOT} thread={BOT_THREAD} />
          </div>
        ) : state.startsWith("phone-automation") ? <div className="h-screen"><AutomationDetail /></div> : state === "phone-connecting" ? <DeviceConnecting t={t} name={PHONE_MAC} error={null} onChoose={noop} /> : state === "phone-add" ? <AddScreen t={t} full={false} onBack={noop} onPair={noop} /> : look || leftover || conversation ? (
          <div className="h-screen">
            <Detail onBack={noop} />
          </div>
        ) : state === "phone-missions" || state === "phone-missions-cut" ? <Screen><MissionsScreen /></Screen> : missionPage ? <Screen><MissionDetail /></Screen> : state === "phone-prs" ? <Screen><PrsScreen /></Screen> : state.startsWith("phone-pr-file") ? <PrFilePage /> : state in PR_PAGE ? <PrDetail /> : state.startsWith("phone-settings") ? <SettingsScreen openSheet={state === "phone-settings-sheet" ? "language" : null} onBack={noop} /> : gatheredScene ? <Screen><ListScreen hosted gathered={{ room: PHONE_ROOM, watch: gatheredWatch }} devicesOpen={devicesOpen} /></Screen> : <Screen><ListScreen hosted devicesOpen={devicesOpen} /></Screen>}
        {starting ? <StartSheet /> : null}
      </div>
      </TalkBots.Provider>
    </TooltipProvider>
  );
}

/** The box every screen of the phone stands in (`App`), as tall as the screen, so a short list keeps its bar at the foot. */
function Screen({ children }: { children: ReactNode }) {
  return <div className="h-screen overflow-y-auto" data-phone-scroller="">{children}</div>;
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
    case "phone-bot-talk-new":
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
