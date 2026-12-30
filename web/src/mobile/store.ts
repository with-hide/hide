// What the phone app shows, as one store the socket writes and the screens
// read (PRD mobile-companion D-08). The list survives a lost connection so it
// can stay on screen while the phone connects again (B23); the detail keeps the
// agent it opened by id, never by name (D-17).

import type { AnsweredHere } from "../answeredHere";
import type { BotPick } from "../deskBoxes";
import type { ComposerFile, FileNotice } from "./uploads";
import { createContext, useContext, useMemo } from "react";
import { create, useStore, type StoreApi } from "zustand";
import { setAgentCopies } from "../agentAdapters";
import type { PressedAnswer } from "../missionAnswer";
import type { DeskAgentId, InputQueue, SessionThreadFindSection, ThreadLeftover } from "../snapshot";
import type { LiveTurnFacts } from "../desk";
import type { DeskQuote } from "../deskQuote";
import type { NoticeStanding, PhoneNotices } from "./protocol";
import type { AgentGroup, AgentKey, AutomationAction, Conversation, DetailTab, DetailView, LookRow, Notice, Notifications, OtherMachine, PhoneAgent, PhoneAsk, PhoneDevice, PhoneAutomation, PhoneItem, PrFileChange, PhoneMission, PhonePr, PhonePrFeedback, PhonePrProject, PhoneThreadPage, PhoneThreadRow, PhoneThreadUpdate, PhoneUsage, Refusal, RowsState, Running, ServerFrame, StartCatalog } from "./protocol";
import { GROUP_ORDER, OLDER_MAX_FILES, askOf, askThread, inputFailure, keyTag, listedAgents, mergeConversation, missionsOnWire, ownListedOf, rejoined, renumbered, sameKey, type OwnListed } from "./protocol";
import { resultContent, sameContent, type LookContent } from "./lookContent";
import { listOrder } from "./lookPages";
import { holds, prHostOf, prOf, type MergeConfirm } from "./prModel";
import { NO_CHOICE, type StartChoice } from "./start";
import { listScopeOf, ownRowsOf, type KindRows } from "./gather";
import type { KeptFrame, KeptFrameType } from "./keptList";
import { looked, sinceSeen, type NewWords } from "./newWords";
import { overReadings } from "./usageModel";
import { reread, searched, type SessionFind } from "./sessionFind";
import type { Away } from "./link";
import { scrollToTop } from "./keptTop";
import { queueShown, sessionShown, type SentMessage } from "./sentWords";

export type Screen =
  /** The native app is still reading its saved connection, so no destination is known yet. */
  | "starting"
  /** No code and no credential on this phone (B13). */
  | "version"
  | "unpaired"
  /** The QR opened this page: "Connect to <Mac>" and Connect (B11). */
  | "pair"
  /** Paired, and the list or a detail is showing. */
  | "app"
  /** hided refused this phone for good: an expired code, the phone limit, a revoke. */
  | "refused";

/**
 * Where the phone stands while no detail is open: the bottom bar's places, 에이전트, 미션 and PR (operator 2026-12-07,
 * mission-135: 알림 and 에이전트 made one, as the desktop sidebar is one list). A bot's room and an automation's page open on
 * the 에이전트 tab, whose bot tiles lead its list.
 */
export type PhoneTab = "agents" | "missions" | "prs";

/**
 * A screen the phone can go back to (mission-131): a tab's list, a page on its tab, or an agent's detail over the place under it.
 * Opening another tab's page records the screen it was opened from (`backTrail`), and that page's back returns there.
 */
export type PhonePlace =
  | { kind: "list"; tab: PhoneTab }
  | { kind: "mission"; id: string }
  | { kind: "pr"; key: string }
  /** The changed lines of file `path` of a pull request; its next file takes its place, so one back goes to the pull request. */
  | { kind: "prFile"; key: string; path: string }
  | { kind: "automation"; id: string }
  | BotPlace
  | { kind: "agent"; key: AgentKey; view: DetailTab; offList?: string; over?: true; under: Exclude<PhonePlace, { kind: "agent" }> };

/**
 * A page of a bot, one at a time (contract B21 on the phone): its lasting conversation, a thread, a new thread written from message
 * `item` of the conversation and not sent yet, and the bot's threads.
 */
export type BotPlace =
  | { kind: "bot"; id: string }
  | { kind: "thread"; bot: string; thread: number }
  | { kind: "start"; bot: string; item: number }
  | { kind: "threads"; bot: string };

/** The most screens the back record keeps; past it the oldest is dropped, so a long walk across tabs never grows it without end. */
export const BACK_TRAIL_CAP = 16;

/** Hide Bot as the last `bots` frame carried it, without its type. */
export type PhoneBotsState = Omit<Extract<ServerFrame, { type: "bots" }>, "type">;

/**
 * The open thread's page: `reading` before the first answer, `gone` once the core has no such thread, `failed` when the read
 * did not come back; `stale` when a later read of a page already shown failed (the page stays, said to be old), and
 * `olderFailed` when its last read of earlier items failed.
 */
export type BotPage = {
  thread: number;
  page: PhoneThreadPage | null;
  state: "reading" | "ok" | "gone" | "failed";
  stale: boolean;
  older: PhoneItem[];
  olderMore: boolean | null;
  olderReading: boolean;
  olderFailed: boolean;
  /** It is the copy this phone kept (`keptTalk.ts`), which the computer has not answered yet. */
  copy?: true;
  /** The last item there was when the person last had it in sight, until the computer has said what came since; and the items that did (`newWords.ts`). */
  seen?: number;
  fresh?: NewWords;
};

/** What is written to an agent and not sent yet, with the question of its tray it answers (`답하기`), and why its words came back when they were sent and not taken (`giveBack`). */
export type ReplyDraft = { text: string; question?: { id: string; text: string }; unsent?: string };

/** How many agents' unsent replies the phone holds; past it the one written longest ago goes. */
export const REPLY_DRAFTS = 32;

/** What a bot's box holds besides its files: the words, the message they answer, and the agent picked to go on with while its own is blocked (contract, Q-5). */
/** `bots` the bots picked from the box's `@` list (PRD bot-to-bot-talk 3), whose `@<name>` its words hold while they go. */
/** `unsent` why its words came back when they were sent and not taken (`giveBack`), until they change. */
export type BotDraft = { text: string; quote?: DeskQuote; next?: DeskAgentId; bots?: readonly BotPick[]; unsent?: string };

/**
 * The open bot's threads past the frame's rows: read by `list`, from the bot's newest back, or carried by the conversation's pages
 * as the threads started from their messages. `cursor` is the oldest thread the last `list` answer carried, where the next read
 * starts, so a thread the frame left out is never skipped by starting below one it kept; null before the first.
 */
export type BotRoomOlder = {
  bot: string;
  rows: PhoneThreadRow[];
  more: boolean;
  cursor: number | null;
  reading: boolean;
  failed: boolean;
  rowsRev: number | null;
  refreshFailed: boolean;
};

/** Whether a confirmation still names what the page shows, on the host the pull request's project reads. */
function holdsOn(confirm: MergeConfirm, pr: PhonePr | null, projects: readonly PhonePrProject[]): boolean {
  return pr !== null && holds(confirm, pr, prHostOf(pr, projects));
}

/** The open pull requests as the last `prs` frame carried them; kept across a lost connection, dimmed under the line once it is out of reach (B45). */
export type PrsState = { projects: PhonePrProject[]; items: PhonePr[]; feedback: PhonePrFeedback | null; omitted: number };

/**
 * The hand-over sheet of one pull request (B44): the prompt and the agent choice stay until a start succeeds, so a refusal or a
 * lost connection never costs what the operator edited. `feedbackId` names the feedback read the prompt is filled from.
 */
export type PrDelegateSheet = {
  key: string;
  prompt: string;
  /** The operator typed in the prompt: a read arriving later no longer replaces it. */
  edited: boolean;
  choice: StartChoice;
  feedbackId: string | null;
  /** The request id waiting for hided's answer. */
  pending: string | null;
  error: Notice | null;
};

/** An answer sent from a mission's page that the core has not yet kept or refused; the page draws it as the desktop's banner does. */
export type MissionAnswerSent = { requestId: string; mission: string; pressed: PressedAnswer };
/** A press that asked the Mac to open a decision's closed View again (`reopen_mission_view`), by its row's `view`. */
export type MissionReopenSent = { requestId: string; mission: string; key: number; view: string };

/**
 * The answer this mission's page waits on, if any. One rule for "a press of this mission is still out":
 * the guard in `answerMission` and the page's buttons read it, so an answer left over from another
 * mission's page never stops this one.
 */
export function answerSentFor(sent: MissionAnswerSent | null, mission: string): MissionAnswerSent | null {
  return sent?.mission === mission ? sent : null;
}

export type Rows = { state: RowsState; text: string; lines: number; more: boolean; alternateScreen?: boolean };

/** The agent's open Views, as the last `looks` frame carried them; `omitted` are the ones past hided's cap. */
export type Looks = { rows: LookRow[]; omitted: number };

/** Which copy of a View is on screen: `kept` while it is the one this phone kept from an earlier look, `receivedAt` when the computer sent it. */
export type LookCopy = { kept: boolean; receivedAt: number | null };

/** A pull request's changed file as it was read at one head; `moved` when that head came in place of the one its lines were just of. */
export type PrFileRead = { key: string; head: string; path: string; moved: boolean; content: LookContent; change: PrFileChange | null };

/**
 * One View opened full screen (B13). `requestId` names the read in flight, so a late frame of an earlier read, or of one the
 * phone retried, is ignored; `shown` is set once the phone told hided it saw the content (D-15). `reading` is the changed file
 * whose lines are being read under a request of their own, one at a time; a file asked meanwhile waits as `loading`. `order` is
 * the order the rows it was pressed among stood in, which its head pages through (`lookPages.ts`), and `copy` which copy of it is on screen.
 */
export type Viewing = { row: LookRow; requestId: string; content: LookContent; shown: boolean; refreshing: boolean; reading: { requestId: string; file: number } | null; order: readonly string[]; copy: LookCopy };

/** A copy not read yet, or read from the computer on this connection. */
export const freshCopy = (receivedAt: number | null = null): LookCopy => ({ kept: false, receivedAt });

/**
 * A Hide Bot thread's 볼 것 (mission-135): the Views of what its sessions and its bot made (`thread_looks`), null until hided
 * listed them, and the one opened full screen, as an agent's detail holds its own; `refused` when hided reads none for it.
 * `direct` when the View was pressed in the conversation itself, whose back returns there and not to the list.
 */
export type ThreadLooks = { thread: number; looks: Looks | null; look: Viewing | null; refused: boolean; direct?: true };

/** A View kept on this phone, opened while its computer is out of reach and no list of it is on screen (`KeptLooks.tsx`). */
export type KeptOpen = { scope: LookScope; look: Viewing };

/** Whose Views a 볼 것 read names: an agent's pane, or a Hide Bot thread's. */
export type LookScope = { device_id: string; pane_id: string } | { thread: number };

/**
 * `moreAskedAt` is the line count when older rows were last asked for, and
 * `olderAskedAt` the cursor older messages were last asked before, so one
 * pull asks once. `conversation` is null until hided says whether the pane
 * has one; `none` leaves the terminal alone on screen. `view` is the half
 * hided reads; `tab` is what is on screen, which is 볼 것 without hided
 * knowing. `looks` is null until hided lists the Views.
 */
export type Detail = {
  key: AgentKey;
  view: DetailView;
  tab: DetailTab;
  rows: Rows | null;
  moreAskedAt: number | null;
  conversation: Conversation | "none" | null;
  olderAskedAt: number | null;
  /** How far the conversation's numbers stand from the computer's own of this reading (`rejoined`); a page before one is asked for by the computer's. */
  shift?: number;
  /** Which conversation it is, as the computer names it (`PhoneAgent.session`). */
  session?: string;
  /**
   * The computer has not answered yet: what stands is what the page `held` as it was opened again, the `copy` this phone kept
   * (`keptTalk.ts`), or what it held as the person came back to it from the terminal, during which the computer read none (`view`).
   */
  awaits?: "held" | "copy" | "view";
  /** Where the words that stand end, as the computer named it with them, and what its agent asked with the card that stands: what words said now are said to (`SentMessage.stood`). A copy's as it was left; null and absent where it is not known. */
  said?: string | null;
  asks?: string;
  /** The agent worked as the copy that stands was left, so its last turn is drawn as it stood then. */
  unfinished?: true;
  /** What the conversation held when the person last had it in sight, until the computer has said what came since; and what did (`newWords.ts`). */
  seen?: readonly PhoneThreadUpdate[];
  fresh?: NewWords;
  /** Opened from another agent's conversation, to which its back returns (`backTrail`); absent, it closes to the page under it. */
  over?: true;
  looks: Looks | null;
  look: Viewing | null;
  /** What the agent asks on its own screen, from a computer that answers; null otherwise. */
  ask: PhoneAsk | null;
  /** What the agent runs now, from a computer that answers; null otherwise. */
  running: Running | null;
  /** The pane's waiting words, from a computer that holds them (PRD desk-queue D-11); null while none wait. */
  queue: InputQueue | null;
  /** The words the pane's terminal input holds, which the strip over the reply shows; null while it holds none or the computer sends none. */
  leftover: ThreadLeftover | null;
  /** The find in its conversation, from its first search until its bar closes. */
  find?: SessionFind | null;
  /**
   * A session that may leave a bounded list frame (a mission a Hide Bot thread started, mission-147), with its name, "" for
   * none. Kept from its first open, even while listed, and in back history: only the computer can say it is gone (`rows`
   * `gone`). Absent for ordinary sessions, whose list membership decides their lifetime.
   */
  offList?: string;
};

/**
 * The start sheet (B42-B44). The text and choice stay until a start succeeds,
 * so a refusal or a lost connection never costs the operator what they typed.
 */
export type StartSheet = {
  open: boolean;
  text: string;
  choice: StartChoice;
  /** The request id waiting for hided's answer. */
  pending: string | null;
  error: Notice | null;
};

export const CLOSED_SHEET: StartSheet = { open: false, text: "", choice: NO_CHOICE, pending: null, error: null };

/** `text` is a reply typed over the terminal; `message` one that stands in its conversation meanwhile (`sentWords.ts`). */
export type PendingInput = { requestId: string; kind: "text" | "message" | "key" | "choice" | "interrupt" | "leftover" };

/** The most keys that wait behind one on its way: past it the keys are drawn off until one is taken. */
export const MAX_WAITING_KEYS = 8;

/** What waits behind the input on its way, emptied: pressed for one pane on one connection, it goes to no other. */
export const NOTHING_WAITS: { waitingKeys: readonly string[]; stopWaits: boolean } = { waitingKeys: [], stopWaits: false };

/**
 * A choice picked on an agent's ask (`askIdentity`): sending, sent, or refused with why. `inTerminal` says nothing more is sent
 * from the phone for that ask: the computer could not say whether the keys landed, or the terminal's highlight moved.
 */
export type ChoiceState = { choice: string; state: "sending" | "sent" } | { choice: string; state: "failed"; notice: Notice; inTerminal: boolean };

/**
 * The asks answered from this phone that it remembers, newest last: enough for days of answers whose asks the phone never sees
 * end, since an answer that may still hold its ask is never dropped for room.
 */
export const ANSWERS_KEPT = 256;

/** Whether an answer still keeps its ask from being answered again from here: sending, sent, or possibly landed. */
function blocks(answer: ChoiceState): boolean {
  return answer.state !== "failed" || answer.inTerminal;
}

/**
 * `answers` with `identity`'s state set, newest last, or null when it cannot be kept: past `ANSWERS_KEPT` the oldest answer that
 * no longer blocks goes first, and one that still blocks is never dropped for room, since its choice may have landed and its ask
 * may still stand; it goes only once its ask has certainly ended (`withoutEnded`).
 */
export function withAnswer(answers: Record<string, ChoiceState>, identity: string, state: ChoiceState): Record<string, ChoiceState> | null {
  const rest = Object.entries(answers).filter(([kept]) => kept !== identity);
  while (rest.length >= ANSWERS_KEPT) {
    const at = rest.findIndex(([, answer]) => !blocks(answer));
    if (at < 0) return null;
    rest.splice(at, 1);
  }
  return Object.fromEntries([...rest, [identity, state]]);
}

/**
 * `answers` without `key`'s answers whose ask has certainly ended, read from what the agent shows now, the same object when none
 * has: an ask tied to a call ends once the agent asks on another call, since an ask names its call only while that call is the
 * only one open, and one known by its turn once the agent's turn is later, since no ask it shows can carry that turn again. An
 * agent that asks nothing, or whose list row says it asks nothing, ends no ask: the same call's approval can show again. An answer
 * on its way stays whatever the agent shows.
 */
export function withoutEnded(answers: Record<string, ChoiceState>, key: AgentKey, now: { call?: string; turn: number }): Record<string, ChoiceState> {
  const ended = Object.entries(answers).filter(([identity, answer]) => {
    const on = answer.state === "sending" ? null : askOf(identity, key);
    if (!on) return false;
    return "call" in on ? now.call !== undefined && now.call !== on.call : on.turn < now.turn;
  });
  if (ended.length === 0) return answers;
  const gone = new Set(ended.map(([identity]) => identity));
  return Object.fromEntries(Object.entries(answers).filter(([identity]) => !gone.has(identity)));
}

export type PhoneState = {
  /** The sample host is open (demoSocket.ts): every host name is marked as sample data and nothing is stored. */
  demo: boolean;
  screen: Screen;
  relayError: "storage" | "busy" | "qrError" | "loadError" | null;
  deviceProtocol: number | null;
  refusal: Refusal | null;
  /** A live, authenticated socket. */
  connected: boolean;
  /** While not `connected`, how far the loss has come (`link.ts`), written by the connection's one clock; screens read `outOfReach` and `quietRetry`. */
  away: Away;
  /** Empty when the page address names no Mac. */
  macName: string;
  /** The room of the computer this page is open on, set where it is entered (`connection.ts`); null on a page with no relay computer. */
  room: string | null;
  /** The core's explicit language as the last `agents` frame carried it; null before the first frame and while unset. */
  interfaceLanguage: string | null;
  /** The operator's color theme as the last `agents` frame carried it; null before the first frame (drawn as Hide). */
  colorTheme: string | null;
  notifications: Notifications;
  vapidKey: string | null;
  /** Null until the first list arrives, this phone's kept copy of the last one or the computer's own; kept across a lost connection. */
  groups: AgentGroup[] | null;
  /**
   * The frames on screen the open connection has not sent: this phone's kept copies (`keptList.ts`), or what was sent before a loss.
   * Each leaves as its own comes, and the rest once the computer has said everything it says at first (`dropUnheard`). Usage is never
   * one: a computer sends it at first only when it knows it, so its silence says nothing.
   */
  unheard: readonly ListFrameType[];
  /**
   * The sessions of the missions Hide Bot's threads started, each with its children, which no group lists (the frame's
   * `folded`, mission-147): opened from a thread's 내 차례 line or a mission's page, never drawn as rows.
   */
  folded: PhoneAgent[];
  /** The paired Mac and the devices it reaches, as the last list carried them. */
  devices: PhoneDevice[];
  /** The agents the last list left out to fit one relay message, shown as a line under the list. */
  agentsOmitted: number;
  /**
   * The 내 차례 count the 모든 기기 list last drew, every computer's rows and own lines together, which the 에이전트 tab's number says
   * while that list is the one shown (mission-131); null while the list is one computer's, whose own count the number says.
   */
  gatheredNeedsYou: number | null;
  /**
   * What this phone's operator chose on the list, which the desktop's sidebar never sees (PRD mobile-companion-ui D-03): a parent's
   * children opened or closed against what the core opened by default, keyed by `device|pane`; and the folds that were opened, keyed
   * `group:<id>`, `gather:<id>` on 모든 기기, or `children:<device|pane>`. Both keep only rows and groups the list still has.
   */
  childrenOpen: Record<string, boolean>;
  foldsOpen: Record<string, true>;
  detail: Detail | null;
  /** The bottom bar's place while no detail is open, and the mission whose page is open on the missions tab; an agent opened from a step returns to it. */
  tab: PhoneTab;
  /** The agents tab of a phone paired with two computers or more: every computer's 내 차례 and 읽을 것 (`all`), or this computer's list (`one`). */
  listScope: "all" | "one";
  /**
   * Whether the open computer offers connections between two Hides, as its hello on this page said; null until it said hello, when
   * its saved answer stands (`PairedHost.deviceConnect`). Only then does the agents tab offer the gathered view.
   */
  deviceConnect: boolean | null;
  /** Whether the open computer reads the thread the phone has open (`thread_look` in its hello on this page). */
  threadLook: boolean;
  /**
   * Whether the open computer answers from the phone (`answer` in its hello on this page): a reply of several lines, the open detail's
   * question card and running line, a pick of a choice. Null until it said hello (`takesLines`).
   */
  answer: boolean | null;
  /** Whether the open computer takes files attached to a reply (`attachments` in its hello on this page); false until it says so, so a computer before it shows no `+`. */
  takesFiles: boolean;
  /** The files the open computer takes in one message (`max_files` in its hello); a longer pick goes as several (`messageParts`). */
  maxFiles: number;
  /**
   * Whether the open computer takes a box's files on a Hide Bot post or reply and reads a sent picture back by the name Hide gave
   * it (`sent_files` in its hello on this page); false until it says so, so a computer before it keeps a bot's box without `+` and
   * a sent file as its name.
   */
  sentFiles: boolean;
  /** Whether the open computer takes another agent for a Hide Bot thread's next turn and `새 주제로 시작` (`switch` in its hello on this page, mission-163); false until it says so, so a computer before it keeps a thread's agent fixed and no room menu. */
  switches: boolean;
  /**
   * The computer's memory of the requests this phone sent, by name (`inputs` in its hello): under the same name it still knows every one
   * sent since it was said; null from a computer that names none.
   */
  inputs: string | null;
  /** Whether the open computer holds a pane's waiting words and takes ■ (`queue` in its hello on this page); false until it says so. */
  queues: boolean;
  /**
   * Whether the open computer keeps a Hide Bot message's 🎤 (`spoken` in its hello on this page, mission-167); false until it says
   * so, so talk mode's turns go to a computer before it unmarked, since it refuses a send field it does not know.
   */
  spokenPosts: boolean;
  /** Whether the open computer takes a person's `@` of bots (`send.to`) and `3번 더` (`talk_more`): `bot_talk` in its hello on this page (PRD bot-to-bot-talk 3); false until it says so, since one before it refuses both. */
  botTalks: boolean;
  /** Whether the open computer is told that a thread's question was answered in its bot's main conversation (`from_conversation` in its hello on this page); false until it says so, since one before it refuses the field. */
  answersFromConversation: boolean;
  /** Whether the open computer takes the answer to a Hide Bot thread's approval card (`bot_approval` in its hello on this page, PRD bot-other-device); false until it says so, so a card on a computer before it is shown alone. */
  botApprovals: boolean;
  /** Whether the open computer takes ■ on a Hide Bot turn (`bot_stop` in its hello on this page); false until it says so, so a bot's box on a computer before it shows no ■. */
  botStops: boolean;
  /** Whether the open computer folds a Hide Bot thread's question card in its core (`ask_fold` in its hello on this page, `bot_ask_fold`); false until it says so, so a card on a computer before it shows no `×`. */
  askFolds: boolean;
  /** Whether it folds several of them in one message (`ask_fold_many` in its hello); false until it says so, so one before it gets a message for each. */
  askFoldsMany: boolean;
  /** Whether the open computer puts an agent's own question away from the phone (`session_ask_fold` in its hello); false until it says so, so its tray shows no `×`. */
  sessionAskFolds: boolean;
  /** Whether the open computer takes Tab, Shift+Tab, Left and Right (`terminal_keys` in its hello on this page); false until it says so, so one before it keeps the five keys. */
  terminalKeys: boolean;
  /** The computer takes a key with Ctrl, Alt or Shift, so the rows' keys are this phone's to choose. */
  terminalChords: boolean;
  /** The computer finds words in a whole conversation, so a conversation's head has a way to its find. */
  finds: boolean;
  /** Whether the open computer sends the changed lines of a change list's files (`look_code` in its hello on this page); false until it says so, so a list from one before it is its names and counts alone. */
  looksCode: boolean;
  /** Whether the open computer sends the changed lines of a pull request's files (`pr_files` in its hello); false until it says so, so a page from one before it lists names and counts alone. */
  prFiles: boolean;
  /** The agents' usage on the open computer, from its last `usage` frame; null until one came and from a computer that sends none. */
  usage: PhoneUsage | null;
  /** The files picked in every box, each naming its own (`ComposerFile.box`), in the order they were picked (`uploads.ts`). */
  files: ComposerFile[];
  /** The one line under a box's files: what was left out, or why an upload stopped. */
  fileNotices: Readonly<Record<string, FileNotice>>;
  /** The other machines the open computer opens that run work of their own, as its last meta frame named them (B56). */
  otherMachines: readonly OtherMachine[];
  missionOpen: string | null;
  /** Null until the first missions frame; kept across a lost connection, dimmed under the line once it is out of reach (B45). */
  missions: PhoneMission[] | null;
  /** The record could not be read on the Mac. */
  missionsFailed: boolean;
  /** The missions the last frame left out (its caps), shown as a line under the list. */
  missionsOmitted: number;
  /** The folds this phone opened on the missions tab: `closed` for 끝남's `모두`, `decided:<mission>` for its skipped lines; only missions the record still has. */
  missionFolds: Record<string, true>;
  /** What was typed for each mission's decision, kept until its answer is accepted (B35). */
  missionDrafts: Record<string, string>;
  missionAnswer: MissionAnswerSent | null;
  missionAnswerError: { mission: string; notice: Notice } | null;
  /** Why the last choice on a mission's safety net card did not reach the core (`settle_mission_net`), shown on that card. */
  missionNetError: { mission: string; notice: Notice } | null;
  /** The press on a closed decision View the page waits on: open again, the agent's 볼 것 opens; refused, its notice shows. */
  missionReopen: MissionReopenSent | null;
  /** Null until the first `automations` frame; kept across a lost connection, dimmed under the line once it is out of reach (PRD automations B35). */
  automations: PhoneAutomation[] | null;
  /** The zone the computer reads schedules in, so a time reads as the schedule does; undefined reads in the phone's own. */
  automationsZone: string | undefined;
  /**
   * The core's one notice list as this computer's last `notices` frame said (mission-135 phone): where each mission, automation and
   * Hide Bot thread stands, which the lists, the Missions tab and the notifications read, and 내 차례's whole count, the 에이전트 tab's and
   * the icon's number; null before it came.
   */
  notices: PhoneNotices | null;
  /** This computer's notices to this app that still stand, as its last `notice_state` frame said; null from a computer that says none. */
  noticeStanding: NoticeStanding | null;
  /** The 볼 것 of the thread on screen, while its `볼 것 N` list is up (mission-135); null otherwise. */
  threadLooks: ThreadLooks | null;
  /** The Views of the Hide Bot conversation on screen, which its replies draw theirs from (`askTalkLooks`): `looks` null until hided listed them. */
  talkLooks: { thread: number; looks: Looks | null } | null;
  /** A kept View opened from the list of an unreachable computer; null otherwise. */
  keptOpen: KeptOpen | null;
  /**
   * A file the operator sent, opened full screen from its chip in a conversation (mission-135 tray-phone), by the name the
   * computer's Hide kept it under, and what the viewer draws of it; null while none is open.
   */
  sentLook: { name: string; stored: string; picture: boolean; content: LookContent } | null;
  /** The automation whose page is open on the 에이전트 tab. */
  automationOpen: string | null;
  /**
   * Hide Bot as this computer's core keeps it (PRD Hide Bot 2 B35); null before the first `bots` frame and on a computer that sends
   * none, so the 에이전트 tab's bot section stands only where a frame listed a bot. Kept across a lost connection, dimmed under the line once it is out of reach.
   */
  bots: PhoneBotsState | null;
  /** The find open over a Hide Bot conversation or thread, its hits newest first; `press` moves with each step. */
  botFind: { thread: number; section: SessionThreadFindSection; hits: readonly number[]; press: number } | null;
  /** What each running turn does now, by thread, in the shape a working line reads (`threadTurnLine`); empty on a computer that sends none. */
  botTurns: Readonly<Record<string, LiveTurnFacts>>;
  /** The screens a page opened from another tab returns to, newest last (`PhonePlace`); the bottom bar empties it. */
  backTrail: PhonePlace[];
  /** Counts what opened without a press on this page, a tapped notification: such a screen stands at once, with no slide (`PageStack.tsx`). */
  unpressed: number;
  /** The bot open on the 에이전트 tab, and the one page open over its conversation: a thread, a new thread from a message (its item), or the bot's threads. */
  botOpen: string | null;
  threadOpen: number | null;
  startOpen: number | null;
  threadsOpen: boolean;
  /** A message the open conversation or thread goes to and lights once (`대화에서 보기`, a found word; contract B20, B23); taken when it went. */
  talkSeek: { thread: number; item: number; press: number } | null;
  /** The bot's page the 에이전트 tab showed when another tab's page opened, which pressing the 에이전트 tab opens again (mission-135); kept in memory only. */
  botKept: BotPlace | null;
  /** Settings, opened from the top button of a list over the tab it was opened on (PRD Hide Bot 2 B35). */
  settingsOpen: boolean;
  /** The open thread's page as hided last answered it, and the items before it read since (`botThreads.ts`). */
  botPage: BotPage | null;
  /** The open bot's lasting conversation, read the same way and kept under the thread opened from it, so going back finds it as it was read. */
  botTalk: BotPage | null;
  botRoomOlder: BotRoomOlder | null;
  /** What was written in each box (`bot:<id>` a bot's conversation, `thread:<n>` a thread, `start:<conversation>:<item>` a new thread, `ask:<n>:<id>` a card's own answer), kept across a lost connection until the core takes it (B36). */
  botDrafts: Record<string, BotDraft>;
  /** The answers sent from a bot's conversation to another thread's question, each shown there until the conversation goes on (`answeredHere.ts`). */
  answeredHere: readonly AnsweredHere[];
  /** The box whose words are on their way, with the message they are (`sent`), and why the last send from a box was not taken. */
  botSending: { requestId: string; box: string; sent?: number } | null;
  botRefusal: { box: string; code: string } | null;
  /** The thread whose ■ this phone pressed and hided has not answered; its button is drawn taken. */
  botStopping: number | null;
  /** A tapped notice of a thread's question (B37), by its ask's id, waiting for the first `bots` frame to name its thread. */
  botNoticed: string | null;
  /** A press sent from the tab that hided has not answered yet; its buttons wait. */
  automationPending: { requestId: string; id: string; action: AutomationAction } | null;
  /** The line under an automation's buttons for a press hided refused or the connection lost. */
  automationNotice: { id: string; notice: Notice } | null;
  /** Null until the first `prs` frame; kept across a lost connection, dimmed under the line once it is out of reach (B45). */
  prs: PrsState | null;
  /** The pull request whose page is open on the PR tab, by `PhonePr.key`. */
  prOpen: string | null;
  /** The path of its changed file whose lines are open over that page. */
  prFile: string | null;
  /** The last file read for it (`prFileRead.ts`). */
  prRead: PrFileRead | null;
  /** The merge confirmation, open on a page; it closes without sending when the page no longer shows what it named. */
  prConfirm: MergeConfirm | null;
  /** A merge sent from a page that hided has not answered yet. */
  prPending: { requestId: string; key: string } | null;
  /** The line under a page's buttons for a read or merge hided refused or the connection lost. */
  prNotice: { key: string; notice: Notice } | null;
  prDelegate: PrDelegateSheet | null;
  /** The pull request just handed to an agent, whose page says so until it is left. */
  prDelegated: string | null;
  /** The deep link waiting for the first list (B32). */
  pendingOpen: AgentKey | null;
  pendingInput: PendingInput | null;
  /** The reply being written to each agent (`keyTag`), kept under another screen and after its detail closes until it is sent. */
  replyDrafts: Record<string, ReplyDraft>;
  /** The words sent from here that the computer does not show yet, in the order pressed (`sentWords.ts`). */
  sent: readonly SentMessage[];
  /** The keys tapped in the open detail's terminal behind the one on its way, in order: each is sent once the one before it was taken (`sendKey`). */
  waitingKeys: readonly string[];
  /** ■ was pressed while something was on its way: it goes as soon as that is answered, and no key waits beside it (`sendInterrupt`). */
  stopWaits: boolean;
  inputError: Notice | null;
  /** The choices picked on agents' asks, by the ask each was picked on (`askIdentity`), kept across the detail closing and the link dropping. */
  answers: Record<string, ChoiceState>;
  /** The choices on their way, by request id, each with the ask it was picked on, kept across the detail closing. */
  answering: Record<string, string>;
  /** Done on a person's turn hided has not answered, or refused (PRD ask-human B19); one at a time, keyed by its declaration. */
  humanTurn: { declaration: string; requestId: string | null; failed: boolean } | null;
  /** One request or failure at a time, keyed by the stable conversation intent. */
  sleepAction: { sleepId: string; requestId: string | null; error: boolean } | null;
  /** Shown once after pairing: Share › Add to Home Screen (B11). */
  installHint: boolean;
  /** What the start sheet lists; null until hided sends it after the sheet opens. */
  startCatalog: StartCatalog | null;
  startSheet: StartSheet;
  /** The agent a start just made, until its row came into the list (`useArrival`). */
  startedAgent: AgentKey | null;
};

const initial: PhoneState = {
  demo: false,
  screen: "unpaired",
  relayError: null,
  deviceProtocol: null,
  refusal: null,
  connected: false,
  away: "retrying",
  macName: "",
  room: null,
  interfaceLanguage: null,
  colorTheme: null,
  notifications: "unasked",
  vapidKey: null,
  groups: null,
  unheard: [],
  folded: [],
  devices: [],
  agentsOmitted: 0,
  gatheredNeedsYou: null,
  childrenOpen: {},
  foldsOpen: {},
  detail: null,
  tab: "agents",
  backTrail: [],
  unpressed: 0,
  listScope: typeof location === "undefined" ? "all" : listScopeOf(new URLSearchParams(location.search)),
  deviceConnect: null,
  threadLook: false,
  answer: null,
  takesFiles: false,
  maxFiles: OLDER_MAX_FILES,
  sentFiles: false,
  switches: false,
  spokenPosts: false,
  botTalks: false,
  answersFromConversation: false,
  botApprovals: false,
  botStops: false,
  askFolds: false,
  askFoldsMany: false,
  sessionAskFolds: false,
  queues: false,
  inputs: null,
  terminalKeys: false,
  terminalChords: false,
  finds: false,
  looksCode: false,
  prFiles: false,
  usage: null,
  files: [],
  fileNotices: {},
  otherMachines: [],
  missionOpen: null,
  missions: null,
  missionsFailed: false,
  missionsOmitted: 0,
  missionFolds: {},
  missionDrafts: {},
  missionAnswer: null,
  missionAnswerError: null,
  missionNetError: null,
  missionReopen: null,
  automations: null,
  automationsZone: undefined,
  notices: null,
  noticeStanding: null,
  threadLooks: null,
  talkLooks: null,
  keptOpen: null,
  sentLook: null,
  automationOpen: null,
  bots: null,
  botTurns: {},
  botFind: null,
  botOpen: null,
  threadOpen: null,
  startOpen: null,
  threadsOpen: false,
  talkSeek: null,
  botKept: null,
  settingsOpen: false,
  botPage: null,
  botTalk: null,
  botRoomOlder: null,
  botDrafts: {},
  answeredHere: [],
  botSending: null,
  botRefusal: null,
  botStopping: null,
  botNoticed: null,
  automationPending: null,
  automationNotice: null,
  prs: null,
  prOpen: null,
  prFile: null,
  prRead: null,
  prConfirm: null,
  prPending: null,
  prNotice: null,
  prDelegate: null,
  prDelegated: null,
  pendingOpen: null,
  pendingInput: null,
  replyDrafts: {},
  sent: [],
  ...NOTHING_WAITS,
  inputError: null,
  answers: {},
  answering: {},
  humanTurn: null,
  sleepAction: null,
  installHint: false,
  startCatalog: null,
  startSheet: CLOSED_SHEET,
  startedAgent: null,
};

const phoneStore = create<PhoneState>(() => initial);
/** The store itself, for a screen on view to draw from (`DrawnFrom`). */
export const livePhone: StoreApi<PhoneState> = phoneStore;

/** The store a screen draws from: the one the socket writes, or, for a screen under another, what it held as it was covered (`PageStack.tsx`). */
export const DrawnFrom = createContext<StoreApi<PhoneState>>(phoneStore);

/** Whether the screen this is called in is the one on view, and not one kept under it. */
export const useOnView = (): boolean => useContext(DrawnFrom) === livePhone;

/** What the phone shows now; as a hook, what the screen it is called in draws (`DrawnFrom`). */
export const usePhone: typeof phoneStore = Object.assign(<T,>(selector: (state: PhoneState) => T = (state) => state as T) => useStore(useContext(DrawnFrom), selector), phoneStore);

/**
 * Whether a reply may have several lines. A computer that has said nothing yet is taken for one that takes them, as every one from
 * 1.2.12 on is, so the field a reply is begun in before its answer is the field it is finished in: another element would close the
 * phone's keyboard. Only an older one's hello makes it the one-line field.
 */
export const takesLines = (state: Pick<PhoneState, "answer">): boolean => state.answer !== false;

/** The computer has been out of reach long enough to say so in words: its last list stands dimmed under them, and what needs it is off. */
export const outOfReach = (state: Pick<PhoneState, "connected" | "away">): boolean => !state.connected && state.away !== "retrying";

/** The connection is being made or made again and nothing needs saying yet: the dot beside the title alone tells it. */
export const quietRetry = (state: Pick<PhoneState, "connected" | "away">): boolean => !state.connected && state.away === "retrying";

export function patch(next: Partial<PhoneState>): void {
  usePhone.setState(next);
}

/**
 * Starts the store over for another computer, as a load of its page would: nothing the open computer sent or this phone asked of it
 * stays. The phone's own language and theme stay until the new computer's first list says them, so the page does not flash.
 */
export function resetForHost(listScope: "all" | "one"): void {
  const { interfaceLanguage, colorTheme, relayError } = usePhone.getState();
  // A page that could not load part of itself still says so: that is the page's, not the computer's. Another computer opens on the
  // 에이전트 tab, where the computer was picked.
  usePhone.setState({ ...initial, screen: "app", listScope, interfaceLanguage, colorTheme, relayError: relayError === "loadError" ? relayError : null }, true);
}

/** Switches the agents tab between every computer and this one, and keeps the choice in the address so a reload keeps it too. */
export function setListScope(scope: "all" | "one"): void {
  patch({ listScope: scope });
  const query = new URLSearchParams(location.search);
  if (scope === "one") query.set("one", "1"); else query.delete("one");
  const search = query.toString();
  window.history.replaceState(window.history.state, "", `${location.pathname}${search ? `?${search}` : ""}${location.hash}`);
}

/** Applies one frame from hided; the socket owns what the frame asks it to do next. */
export function applyFrame(frame: ServerFrame): void {
  const state = usePhone.getState();
  if (state.unheard.some((type) => type === frame.type)) patch({ unheard: state.unheard.filter((type) => type !== frame.type) });
  switch (frame.type) {
    case "paired":
      patch({ screen: "app", installHint: true });
      return;
    case "hello":
      patch({
        screen: "app",
        connected: true,
        refusal: null,
        macName: frame.mac_name ?? "",
        vapidKey: frame.vapid_public_key,
        notifications: frame.notifications,
        deviceConnect: frame.device_connect === true,
        threadLook: frame.thread_look === true,
        answer: frame.answer === true,
        takesFiles: frame.attachments === true,
        maxFiles: typeof frame.max_files === "number" && frame.max_files >= 1 ? Math.floor(frame.max_files) : OLDER_MAX_FILES,
        sentFiles: frame.sent_files === true,
        switches: frame.switch === true,
        spokenPosts: frame.spoken === true,
        botTalks: frame.bot_talk === true,
        answersFromConversation: frame.from_conversation === true,
        botApprovals: frame.bot_approval === true,
        botStops: frame.bot_stop === true,
        askFolds: frame.ask_fold === true,
        askFoldsMany: frame.ask_fold_many === true,
        sessionAskFolds: frame.session_ask_fold === true,
        queues: frame.queue === true,
        inputs: typeof frame.inputs === "string" ? frame.inputs : null,
        terminalKeys: frame.terminal_keys === true,
        terminalChords: frame.terminal_chords === true,
        finds: frame.find === true,
        looksCode: frame.look_code === true,
        prFiles: frame.pr_files === true,
        ...(frame.pr_files === true ? {} : { prFile: null }),
        unheard: heldFrames(state),
        botTurns: {},
        // A search ended with the connection that asked it: the next press searches the term again.
        ...(state.detail?.find ? { detail: { ...state.detail, find: null } } : {}),
        // Usage and `look_code` came in one release: a computer put back to an older one sends neither, so its last usage goes.
        ...(frame.look_code === true ? {} : { usage: null }),
      });
      return;
    case "usage":
      patch({ usage: overReadings({ preferences: frame.preferences, agents: frame.agents }, state.usage) });
      return;
    case "queue":
      // Only the open detail's: a frame for one that closed since is not this one's.
      if (state.detail && sameKey(state.detail.key, frame)) patch({ detail: { ...state.detail, queue: frame.queue }, sent: queueShown(state.sent, state.detail.key, frame.queue) });
      return;
    case "leftover":
      // The strip says what the line said until it came.
      if (!state.detail || !sameKey(state.detail.key, frame)) return;
      patch({ detail: { ...state.detail, leftover: frame.leftover }, ...(frame.leftover && state.inputError?.key === "desk.leftover.refused" ? { inputError: null } : {}) });
      if (frame.leftover && state.replyDrafts[keyTag(state.detail.key)]?.unsent === "terminal_holds") setReplyDraft(state.detail.key, { unsent: undefined });
      return;
    case "meta":
      patch({ otherMachines: frame.machines ?? [] });
      return;
    case "notice_state":
      patch({ noticeStanding: { tags: frame.tags, complete: frame.complete } });
      return;
    case "agents":
      // The open computer's copies name its rows; a frame always carries the whole set.
      setAgentCopies(frame.agent_copies);
      patch({
        groups: frame.groups,
        folded: frame.folded ?? [],
        // A listed agent's turn tells only that an ask known by an earlier turn ended; a call's ask waits for its own detail.
        answers: listedAgents(frame.groups).reduce((answers, agent) => (agent.changed_at_unix_ms === null ? answers : withoutEnded(answers, agent, { turn: agent.changed_at_unix_ms })), state.answers),
        devices: frame.devices,
        agentsOmitted: frame.omitted ?? 0,
        ...keptChoices(state, frame.groups),
        interfaceLanguage: frame.interface_language,
        colorTheme: frame.color_theme,
      });
      return;
    case "missions": {
      const listed = new Set(frame.items.map((mission) => mission.id));
      patch({
        missions: missionsOnWire(frame.items),
        missionsFailed: frame.failed,
        missionsOmitted: frame.omitted ?? 0,
        // A mission that left the record takes its page and its draft with it.
        missionOpen: state.missionOpen && listed.has(state.missionOpen) ? state.missionOpen : null,
        missionDrafts: Object.fromEntries(Object.entries(state.missionDrafts).filter(([id]) => listed.has(id))),
        missionFolds: Object.fromEntries(Object.entries(state.missionFolds).filter(([key]) => !key.startsWith("decided:") || listed.has(key.slice("decided:".length)))),
      });
      return;
    }
    case "input_lost": {
      // The keys behind the lost one were tapped over a screen it never reached.
      if (state.detail && sameKey(state.detail.key, frame)) patch({ inputError: inputFailure(frame.kind), waitingKeys: [] });
      return;
    }
    case "bot_turns":
      patch({ botTurns: Object.fromEntries(Object.entries(frame.threads).map(([thread, turn]) => [thread, { text: turn.writing ? "…" : "", step: turn.step, loading: turn.loading, started_at_ms: turn.since_unix_ms }])) });
      return;
    case "bots": {
      const bots: PhoneBotsState = { bots: frame.bots, agents: frame.agents && frame.added_agents ? [...frame.agents, ...frame.added_agents] : frame.agents, rows: frame.rows, omitted: frame.omitted, asks: frame.asks, resting: frame.resting, unreadable: frame.unreadable, device_bots: frame.device_bots };
      // A bot that left the list (deleted, or Hide Bot turned off) takes its room and its thread's page with it.
      const open = state.botOpen !== null && bots.bots.some((bot) => bot.id === state.botOpen) ? state.botOpen : null;
      // A thread opened by its number before the bots were known may be the bot's conversation, which is no page of its own.
      const talk = bots.bots.find((bot) => bot.id === open)?.conversation?.number;
      const thread = open === null || state.threadOpen === talk ? null : state.threadOpen;
      patch({
        bots,
        botOpen: open,
        threadOpen: thread,
        ...(open === null ? { startOpen: null, threadsOpen: false, talkSeek: null, botTalk: null } : {}),
        botPage: thread !== null && state.botPage?.thread === thread ? state.botPage : null,
        botRoomOlder: open !== null && state.botRoomOlder?.bot === open ? state.botRoomOlder : null,
      });
      if (state.botNoticed !== null) openBotAsk(state.botNoticed);
      return;
    }
    case "automations": {
      const listed = new Set(frame.items.map((automation) => automation.id));
      patch({
        automations: frame.items,
        automationsZone: frame.zone ?? undefined,
        // An automation that left the list takes its page and its line with it.
        automationOpen: state.automationOpen && listed.has(state.automationOpen) ? state.automationOpen : null,
        automationNotice: state.automationNotice && listed.has(state.automationNotice.id) ? state.automationNotice : null,
      });
      return;
    }
    case "notices": {
      patch({ notices: { items: frame.items, omitted: frame.omitted, needs_you: frame.needs_you } });
      return;
    }
    case "prs": {
      const items = frame.items;
      const listed = new Set(items.map((pr) => pr.key));
      patch({
        prs: { projects: frame.projects, items, feedback: frame.feedback, omitted: frame.omitted ?? 0 },
        // A pull request that left the list takes its page, its confirmation and its sheet with it.
        ...(state.prOpen && listed.has(state.prOpen) ? {} : { prOpen: null, prFile: null }),
        prConfirm: state.prConfirm && holdsOn(state.prConfirm, prOf(items, state.prConfirm.key), frame.projects) ? state.prConfirm : null,
        prDelegate: state.prDelegate && listed.has(state.prDelegate.key) ? state.prDelegate : null,
        prNotice: state.prNotice && listed.has(state.prNotice.key) ? state.prNotice : null,
        prDelegated: state.prDelegated && listed.has(state.prDelegated) ? state.prDelegated : null,
      });
      return;
    }
    case "sleep_result":
      if (state.sleepAction?.requestId === frame.request_id && state.sleepAction?.sleepId === frame.sleep_id) {
        patch({ sleepAction: { sleepId: frame.sleep_id, requestId: null, error: !frame.ok } });
      }
      return;
    case "rows": {
      const detail = state.detail;
      if (!detail || !sameKey(detail.key, frame)) return;
      const rows: Rows =
        frame.state === "ok"
          ? { state: "ok", text: frame.text ?? "", lines: frame.lines ?? 0, more: frame.more ?? false, alternateScreen: frame.alternate_screen ?? false }
          : { state: frame.state, text: detail.rows?.text ?? "", lines: detail.rows?.lines ?? 0, more: false };
      patch({ detail: { ...detail, rows } });
      return;
    }
    case "conversation": {
      const detail = state.detail;
      if (!detail || !sameKey(detail.key, frame)) return;
      const current = detail.conversation === "none" ? null : detail.conversation;
      // Read anew, it goes on from what the phone held of it, so the place being read stays where it is.
      const anew = frame.state === "ok" && (frame.mode === "reset" || !frame.mode);
      const other = detail.session !== undefined && !!frame.session && frame.session !== detail.session;
      const joined = anew && !other ? rejoined(current, frame) : null;
      const shift = anew ? (joined?.shift ?? 0) : (detail.shift ?? 0);
      const conversation = frame.state !== "ok" ? "none" : (joined?.conversation ?? mergeConversation(current, renumbered(frame, shift)));
      const running = frame.state !== "ok" ? null : frame.running === undefined ? detail.running : frame.running;
      const find = detail.find && conversation !== "none" && (frame.mode === "reset" || !frame.mode) ? reread(detail.find, conversation, frame.found) : detail.find;
      // Numbered anew, the line over the new words has lost its place; what was last seen of another conversation is none of this one's.
      const answers = anew || detail.awaits === "view";
      const told: Partial<Detail> = conversation === "none" || other ? { seen: undefined, fresh: undefined }
        : { ...(anew && !joined ? { fresh: undefined } : {}), ...(detail.seen && (answers || frame.mode === "older") && !conversation.apart && looked() ? sinceSeen(detail.seen, conversation) : {}) };
      const heard: Partial<Detail> = conversation === "none" || anew ? { awaits: undefined, unfinished: undefined, session: frame.session ?? undefined } : answers && frame.mode === "append" ? { awaits: undefined } : {};
      // In the one change: the words a record brings take the place of the ones this phone drew.
      const sent = conversation === "none" ? state.sent : sessionShown(state.sent, detail.key, conversation, { anew: anew && joined === null, dropFrom: typeof frame.drop_from === "number" ? frame.drop_from + shift : null });
      // An older page brings none of the newest words, and one around a found word is not where they are said.
      const said = conversation === "none" ? undefined : conversation.apart ? null : frame.mode === "older" ? detail.said : frame.stand !== undefined ? frame.stand : anew ? null : detail.said;
      patch({ detail: { ...detail, conversation, shift, running, find, said, ...heard, ...told }, sent });
      return;
    }
    case "found": {
      const detail = state.detail;
      if (!detail?.find || !sameKey(detail.key, frame) || !detail.conversation || detail.conversation === "none") return;
      // The record was replaced under the search: the next press searches it again.
      if (frame.unavailable === "record_changed" || frame.term === detail.find.section.term) patch({ detail: { ...detail, find: searched(detail.find, detail.conversation, frame) } });
      return;
    }
    case "ask": {
      const detail = state.detail;
      if (!detail || !sameKey(detail.key, frame)) return;
      // A choice belongs to the ask it was picked on (`askIdentity`, read by the card), so a new ask starts fresh and an answered
      // one that stays open under a new turn, as a permission does until its command ends, keeps its mark; an ask this one shows
      // has certainly ended lets its answer go.
      const ask = frame.ask;
      const answers = ask ? withoutEnded(state.answers, detail.key, { call: ask.call, turn: Number(ask.turn) }) : state.answers;
      patch({ detail: { ...detail, ask, asks: frame.asks }, answers });
      return;
    }
    case "looks": {
      const looks = { rows: frame.views, omitted: frame.omitted };
      if ("thread" in frame) {
        if (state.talkLooks?.thread === frame.thread) patch({ talkLooks: { thread: frame.thread, looks: frame.refused === true ? null : looks } });
        const shown = state.threadLooks;
        // A View opened from the tray before its list came takes the list's own facts of it (its kind, when it was opened).
        const listed = shown?.look ? frame.views.find((one) => one.id === shown.look!.row.id) : undefined;
        if (shown?.thread === frame.thread) patch({ threadLooks: { ...shown, looks, refused: frame.refused === true, look: listed && shown.look ? { ...shown.look, row: listed, order: shown.look.order.length > 0 ? shown.look.order : listOrder(frame.views, shown.look.row) } : shown.look } });
        return;
      }
      const detail = state.detail;
      if (!detail || !sameKey(detail.key, frame)) return;
      // A View opened before the list came takes the list's order to page through.
      const look = detail.look && detail.look.order.length === 0 ? { ...detail.look, order: listOrder(frame.views, detail.look.row) } : detail.look;
      patch({ detail: { ...detail, looks, look } });
      return;
    }
    case "look_result":
      showLook(frame.request_id, resultContent(frame.state, frame.url, frame.reason, frame.opens_at));
      return;
    case "look_changes":
      showLook(frame.request_id, { state: "changes", list: frame.request_id, files: frame.files, opened: frame.opened, count: frame.count, added: frame.added, removed: frame.removed, code: {} });
      return;
    case "start_catalog":
      patch({ startCatalog: { targets: frame.targets, core_platform: frame.core_platform, kinds: frame.kinds, ...(frame.agents ? { agents: frame.agents } : {}), remembered: frame.remembered, omitted: frame.omitted ?? 0 } });
      return;
    case "push_state":
      patch({ notifications: frame.notifications === "on" ? "on" : state.notifications });
      return;
    default:
      return;
  }
}

/** The frames a computer always sends at first. */
type ListFrameType = Exclude<KeptFrameType, "usage">;

/** Each such frame's part of the store, empty: what stands while the computer sent none. */
const NONE_SENT = {
  meta: { otherMachines: [] },
  agents: { groups: null, folded: [], devices: [], agentsOmitted: 0 },
  missions: { missions: null, missionsFailed: false, missionsOmitted: 0 },
  prs: { prs: null },
  automations: { automations: null, automationsZone: undefined },
  bots: { bots: null, botTurns: {} },
  notices: { notices: null },
} satisfies Record<ListFrameType, Partial<PhoneState>>;

/** The kinds of frame the screen draws something from now. */
function heldFrames(state: PhoneState): ListFrameType[] {
  const held: Record<ListFrameType, boolean> = {
    meta: state.otherMachines.length > 0,
    agents: state.groups !== null, missions: state.missions !== null || state.missionsFailed, prs: state.prs !== null, automations: state.automations !== null,
    bots: state.bots !== null, notices: state.notices !== null,
  };
  return (Object.keys(held) as ListFrameType[]).filter((type) => held[type]);
}

/**
 * The computer has sent everything it sends at first: what it did not say again it has none of now (an older Hide put back on it), so what was drawn of it goes. Returns the kinds that went, whose kept copies go too.
 */
export function dropUnheard(): readonly ListFrameType[] {
  const { unheard } = usePhone.getState();
  if (unheard.length > 0) patch({ ...Object.assign({}, ...unheard.map((type) => NONE_SENT[type])), unheard: [] });
  return unheard;
}

/** Whether the computer itself said what its list, notices and own lines are now, which a notification is closed by; a kept copy never closes one. */
export const heardLists = (state: Pick<PhoneState, "connected" | "unheard">): boolean => state.connected && state.unheard.every((type) => type === "prs" || type === "meta");

/**
 * Draws what this phone kept of the computer being opened, before its connection is made. A page the address asked for stays asked
 * for: the kept copy may be from before it, and only the computer's own frame can say it is gone.
 */
export function applyKept(frames: readonly KeptFrame[]): void {
  if (frames.length === 0) return;
  const { missionOpen, automationOpen, prOpen, prFile, botOpen, threadOpen, startOpen, threadsOpen, talkSeek, botNoticed } = usePhone.getState();
  patch({ botNoticed: null });
  for (const frame of frames) applyFrame(frame);
  patch({ unheard: heldFrames(usePhone.getState()), missionOpen, automationOpen, prOpen, prFile, botOpen, threadOpen, startOpen, threadsOpen, talkSeek, botNoticed });
}

/**
 * The 볼 것 on screen and its View opened full screen: a Hide Bot thread's while its list is up, else the open detail's; null
 * with neither. Every read of a View goes through it, so the two share one viewer.
 */
export function lookOn(state: PhoneState = usePhone.getState()): { scope: LookScope; look: Viewing | null } | null {
  if (state.keptOpen) return state.keptOpen;
  if (state.threadLooks) return { scope: { thread: state.threadLooks.thread }, look: state.threadLooks.look };
  if (state.detail) return { scope: { device_id: state.detail.key.device_id, pane_id: state.detail.key.pane_id }, look: state.detail.look };
  return null;
}

/** Puts `look` on the 볼 것 on screen (`lookOn`). */
export function putLook(look: Viewing | null): void {
  const { threadLooks, detail, keptOpen } = usePhone.getState();
  if (keptOpen) patch({ keptOpen: look ? { ...keptOpen, look } : null });
  else if (threadLooks) patch({ threadLooks: { ...threadLooks, look } });
  else if (detail) patch({ detail: { ...detail, look } });
}

/** The answers that say nothing new of a View: the copy this phone kept stays on screen under them. */
const HELD_OVER: ReadonlySet<LookContent["state"]> = new Set(["failed", "budget_spent", "device_unreachable", "no_window", "page"]);

/** Whether an answer leaves a kept copy standing (`HELD_OVER`), rather than replacing it or saying the View is gone. */
export const heldOver = (content: LookContent): boolean => HELD_OVER.has(content.state);

/** Puts `content` on the View the phone is looking at, or on its changed file, when it is the answer to the read in flight. */
export function showLook(requestId: string, content: LookContent): void {
  const look = lookOn()?.look;
  if (look?.reading?.requestId === requestId && look.content.state === "changes") {
    putLook({ ...look, reading: null, content: { ...look.content, code: { ...look.content.code, [look.reading.file]: content } } });
    return;
  }
  if (!look || look.requestId !== requestId) return;
  if (look.copy.kept && heldOver(content)) putLook({ ...look, refreshing: false });
  // The same content read again keeps the object on screen, so the page or the PDF drawn from it is not drawn anew under the reader.
  else putLook({ ...look, content: sameContent(look.content, content) ? look.content : content, copy: freshCopy(Date.now()), refreshing: false });
}

/** The choices this phone made that still name a row or group of the new list, so a long session keeps no stale ones. */
function keptChoices(state: PhoneState, groups: AgentGroup[]): Pick<PhoneState, "childrenOpen" | "foldsOpen"> {
  const rows = new Set(listedAgents(groups).map((agent) => keyTag(agent)));
  const folds = new Set([...GROUP_ORDER.map(foldKey.gathered), ...groups.map((group) => foldKey.group(group.group)), ...[...rows].map(foldKey.children)]);
  return {
    childrenOpen: Object.fromEntries(Object.entries(state.childrenOpen).filter(([tag]) => rows.has(tag))),
    foldsOpen: Object.fromEntries(Object.entries(state.foldsOpen).filter(([key]) => folds.has(key))),
  };
}

export const foldKey = {
  group: (id: string) => `group:${id}`,
  /** The same group on 모든 기기, whose computers may fold what the open one does not. */
  gathered: (id: string) => `gather:${id}`,
  children: (tag: string) => `children:${tag}`,
};

/** Opens or closes a parent's children on this phone only. */
export function setChildrenOpen(agent: PhoneAgent, open: boolean): void {
  usePhone.setState((state) => ({ childrenOpen: { ...state.childrenOpen, [keyTag(agent)]: open } }));
}

/** Opens a fold in place: a group's or a parent's "더 보기". */
export function openFold(key: string): void {
  usePhone.setState((state) => ({ foldsOpen: { ...state.foldsOpen, [key]: true } }));
}

/** A press on the bottom bar: that tab's list, with no page open and nothing to go back to. */
export function setTab(tab: PhoneTab): void {
  usePhone.setState({ ...placeFields(usePhone.getState(), { kind: "list", tab }), backTrail: [] });
}

/**
 * A tab pressed in the bottom bar. The 에이전트 tab pressed from another opens the bot room or thread it showed when it
 * was left, the bot still listed (`botKept`, operator 2026-12-07, mission-135); otherwise a tab opens on its list, and the one
 * whose list is on view takes it to its top.
 */
export function pressTab(tab: PhoneTab): void {
  const state = usePhone.getState();
  const at = placeOf(state);
  if (at.kind === "list" && at.tab === tab) {
    scrollToTop();
    return;
  }
  const kept = state.botKept;
  if (tab === "agents" && state.tab !== "agents" && kept && state.bots?.bots.some((bot) => bot.id === botOfPlace(kept))) {
    usePhone.setState({ ...placeFields(state, kept), backTrail: [] });
    return;
  }
  setTab(tab);
}

/**
 * The open bot and thread kept in the address (`?bot=<id>&thread=<n>`), so a reload opens them again (`openAsked`), as
 * `one` keeps the list's scope; nothing is stored besides the address.
 */
export function followBotAddress(state: PhoneState, previous: PhoneState): void {
  if (state.botOpen === previous.botOpen && state.threadOpen === previous.threadOpen) return;
  const query = new URLSearchParams(location.search);
  if (state.botOpen !== null) query.set("bot", state.botOpen); else query.delete("bot");
  if (state.botOpen !== null && state.threadOpen !== null) query.set("thread", String(state.threadOpen)); else query.delete("thread");
  const search = query.toString();
  window.history.replaceState(window.history.state, "", `${location.pathname}${search ? `?${search}` : ""}${location.hash}`);
}

/** The screen on view now, as the back record keeps it; Settings is no place of its own, since it opens only over a list. */
export function placeOf(state: PhoneState): PhonePlace {
  const under = pageOf(state);
  return state.detail ? { kind: "agent", key: state.detail.key, view: state.detail.tab, ...(state.detail.offList === undefined ? {} : { offList: state.detail.offList }), ...(state.detail.over ? { over: true as const } : {}), under } : under;
}

function pageOf(state: PhoneState): Exclude<PhonePlace, { kind: "agent" }> {
  if (state.tab === "missions" && state.missionOpen !== null) return { kind: "mission", id: state.missionOpen };
  if (state.tab === "prs" && state.prOpen !== null) return state.prFile === null ? { kind: "pr", key: state.prOpen } : { kind: "prFile", key: state.prOpen, path: state.prFile };
  if (state.tab === "agents" && state.automationOpen !== null) return { kind: "automation", id: state.automationOpen };
  if (state.tab === "agents" && state.botOpen !== null) {
    const bot = state.botOpen;
    if (state.threadOpen !== null) return { kind: "thread", bot, thread: state.threadOpen };
    if (state.startOpen !== null) return { kind: "start", bot, item: state.startOpen };
    return state.threadsOpen ? { kind: "threads", bot } : { kind: "bot", id: bot };
  }
  return { kind: "list", tab: state.tab };
}

/** The tab a screen belongs to. */
export function placeTab(place: PhonePlace): PhoneTab {
  switch (place.kind) {
    case "list": return place.tab;
    case "agent": return placeTab(place.under);
    case "mission": return "missions";
    case "pr": case "prFile": return "prs";
    case "automation": case "bot": case "thread": case "start": case "threads": return "agents";
  }
}

const botOfPlace = (place: BotPlace): string => (place.kind === "bot" ? place.id : place.bot);

/** `place` as a bot's page, null for any other screen. */
function botPlace(place: PhonePlace): BotPlace | null {
  switch (place.kind) {
    case "bot": case "thread": case "start": case "threads": return place;
    default: return null;
  }
}

/**
 * The back record after opening `to`: the screen on view joins it, on its own tab or another, so back steps through every screen
 * that opened the next (the automations screen opened from the 에이전트 tab, then an automation from it); opening the screen on
 * view again adds nothing, and the oldest is dropped past the cap.
 */
function trailTo(state: PhoneState, to: PhonePlace): PhonePlace[] {
  const from = placeOf(state);
  if (JSON.stringify(from) === JSON.stringify(to)) return state.backTrail;
  readOf.set(from, { detail: state.detail, botPage: state.botPage, botTalk: state.botTalk, botRoomOlder: state.botRoomOlder });
  for (const place of state.backTrail.slice(0, 1 - KEPT_UNDER)) readOf.delete(place);
  return [...state.backTrail, from].slice(-BACK_TRAIL_CAP);
}

/** What a screen of the back record had read of its conversation as it was left, so going back shows it at once while it is read again. */
type PlaceRead = Pick<PhoneState, "detail" | "botPage" | "botTalk" | "botRoomOlder">;
/**
 * How many screens are kept under the one on view, as they are drawn (`stack.ts`) and with what they had read: a list, a mission and an
 * agent opened from it are the usual walk, and each back's swipe shows the next one as it was left. What one costs is its memory.
 */
export const KEPT_UNDER = 3;
const readOf = new WeakMap<PhonePlace, PlaceRead>();

/** An agent's detail before anything of it was read. */
export function unreadDetail(key: AgentKey, tab: DetailTab, offList?: string): Detail {
  return { key, view: "conversation", tab, rows: null, moreAskedAt: null, conversation: null, olderAskedAt: null, looks: null, look: null, ask: null, running: null, queue: null, leftover: null, ...(offList === undefined ? {} : { offList }) };
}

/** The detail going back to `place` shows: what was read of its agent as it was left, while the newest few are kept; null for any other screen. */
function detailOf(place: PhonePlace): Detail | null {
  if (place.kind !== "agent") return null;
  const left = readOf.get(place)?.detail;
  // A search ended with the connection's read of that conversation.
  return left && sameKey(left.key, place.key) ? { ...left, find: null } : { ...unreadDetail(place.key, place.view, place.offList), ...(place.over ? { over: true as const } : {}) };
}

/** Where a page's own back goes when no screen it was opened from is recorded; null for a list, which has none. */
function homeOf(place: Exclude<PhonePlace, { kind: "agent" }>): PhonePlace | null {
  switch (place.kind) {
    case "list": return null;
    case "mission": case "pr": case "automation": case "bot": return { kind: "list", tab: placeTab(place) };
    case "prFile": return { kind: "pr", key: place.key };
    case "thread": case "start": case "threads": return { kind: "bot", id: place.bot };
  }
}

/** A screen as the stack of them names it (`PageStack.tsx`): a place, or Settings, which opens only over a list. */
export type StackPlace = PhonePlace | { kind: "settings" };

/**
 * One step back from the screen on view, as a change of the store: an agent's detail to what it stands over, Settings to its list, a
 * page to the screen it was opened from, else to its own home. Null for a list, which goes back to nothing. The one rule of where back
 * goes: the back button (`popBack`), the screen drawn under (`backState`) and the order they stand in (`placesBack`) all read it.
 */
function stepBack(state: PhoneState): Partial<PhoneState> | null {
  if (state.detail && !(state.detail.over && state.backTrail.length > 0)) return { detail: null };
  if (!state.detail && state.settingsOpen) return { settingsOpen: false };
  const page = pageOf(state);
  const place = state.detail || page.kind !== "list" ? state.backTrail.at(-1) ?? homeOf(page) : null;
  if (!place) return null;
  // Back closes the room or thread it leaves: the 에이전트 tab keeps nothing of it.
  const left = !state.detail && botPlace(page) ? { botKept: null } : {};
  return { ...placeFields(state, place), ...left, detail: detailOf(place), backTrail: state.backTrail.slice(0, -1) };
}

/** The store as going back once from the screen on view leaves it, for drawing the screen under it before anyone goes there. */
export const backState = (state: PhoneState): PhoneState => ({ ...state, ...stepBack(state) });

/** The screen on view and, after it, every screen going back from it passes, the nearest first. */
export function placesBack(state: PhoneState): StackPlace[] {
  const places: StackPlace[] = [];
  for (let at = state, step: Partial<PhoneState> | null = {}; step; step = stepBack(at), at = { ...at, ...step }) places.push(placeOnView(at));
  return places;
}

/** The screen on view, the first of `placesBack`. */
export const placeOnView = (state: PhoneState): StackPlace => (!state.detail && state.settingsOpen ? { kind: "settings" } : placeOf(state));

/** The back record as another agent's conversation opens over the one on view, which its own back returns to. */
export function overAgent(state: PhoneState, key: AgentKey): Pick<PhoneState, "backTrail"> & { over: boolean } {
  const over = state.detail !== null && !sameKey(state.detail.key, key);
  return { over, backTrail: over ? trailTo(state, { kind: "agent", key, view: "conversation", under: pageOf(state) }) : state.backTrail };
}

/** What puts `place` on view, every other page on its tab closed; an agent's detail over it is its caller's (`stepBack`). */
function placeFields(state: PhoneState, place: PhonePlace): Partial<PhoneState> {
  const page = place.kind === "agent" ? place.under : place;
  // A room or thread left for another tab is kept for the 에이전트 tab's press (`pressTab`); any page of that tab replaces it.
  const botKept = placeTab(page) === "agents" ? null : botPlace(pageOf(state)) ?? state.botKept;
  const closed: Partial<PhoneState> = {
    botKept,
    tab: placeTab(page), settingsOpen: false, missionOpen: null, missionAnswerError: null, missionNetError: null, prOpen: null, prFile: null, prConfirm: null, prNotice: null, prDelegated: null,
    automationOpen: null, automationNotice: null, botOpen: null, threadOpen: null, startOpen: null, threadsOpen: false, talkSeek: null, botPage: null, botTalk: null, botRoomOlder: null, botRefusal: null, threadLooks: null,
  };
  // Every page of one bot keeps what was read of its conversation and its threads, so going back finds them as they stood; one gone
  // back to from elsewhere shows what it had read as it was left.
  const bot = botPlace(page);
  const read = bot && state.botOpen === botOfPlace(bot) ? state : bot ? readOf.get(place) : undefined;
  if (read) Object.assign(closed, { botTalk: read.botTalk, botRoomOlder: read.botRoomOlder });
  switch (page.kind) {
    case "list": return closed;
    case "mission": return { ...closed, missionOpen: page.id };
    // What the last merge or hand-over did stays said on the page a file is opened over and gone back to.
    case "pr": case "prFile": return { ...closed, prOpen: page.key, prFile: page.kind === "pr" ? null : page.path, ...(state.prOpen === page.key ? { prNotice: state.prNotice, prDelegated: state.prDelegated } : {}) };
    case "automation": return { ...closed, automationOpen: page.id, automationNotice: state.automationNotice?.id === page.id ? state.automationNotice : null };
    case "bot": return { ...closed, botOpen: page.id };
    case "thread": return { ...closed, botOpen: page.bot, threadOpen: page.thread, botPage: read?.botPage?.thread === page.thread ? read.botPage : null };
    case "start": return { ...closed, botOpen: page.bot, startOpen: page.item };
    case "threads": return { ...closed, botOpen: page.bot, threadsOpen: true };
  }
}

/**
 * Goes back one step and returns the screen gone back to, null on a list; its caller asks the computer again for an agent it names
 * (`goBack`). One change of the store, so no other screen stands in between.
 */
export function popBack(): StackPlace | null {
  const step = stepBack(usePhone.getState());
  if (!step) return null;
  usePhone.setState(step);
  return placeOnView(usePhone.getState());
}

export function openSettings(): void {
  usePhone.setState({ settingsOpen: true });
}

/** Opens a bot's room, from its tile in the 에이전트 tab's bot section. */
export function openBot(id: string): void {
  const to: PhonePlace = { kind: "bot", id };
  usePhone.setState((state) => ({ ...placeFields(state, to), backTrail: trailTo(state, to) }));
}

/** Where thread number `thread` of `bot` is shown: a thread's own page, or the bot's conversation for the number that is the conversation's. */
function threadPlace(state: PhoneState, bot: string, thread: number): BotPlace {
  return state.bots?.bots.find((one) => one.id === bot)?.conversation?.number === thread ? { kind: "bot", id: bot } : { kind: "thread", bot, thread };
}

/** `thread` goes to message `item` once its page stands. */
const seekOf = (state: PhoneState, thread: number, item: number) => ({ thread, item, press: (state.talkSeek?.press ?? 0) + 1 });

/** Opens a thread's page, from its line in the conversation, from the bot's threads, from 내 차례 or from a notice (B37); at message `item` where a search found its words or a check asks. */
export function openThread(bot: string, thread: number, item?: number): void {
  usePhone.setState((state) => {
    const to = threadPlace(state, bot, thread);
    return { ...placeFields(state, to), backTrail: trailTo(state, to), ...(item === undefined ? {} : { talkSeek: seekOf(state, thread, item) }) };
  });
}

/** Thread `thread`'s row wherever the phone holds it: the frame's, else one it read past the frame. */
export function heldRow(state: Pick<PhoneState, "bots" | "botRoomOlder">, thread: number): PhoneThreadRow | null {
  return state.bots?.rows.find((row) => row.number === thread) ?? state.botRoomOlder?.rows.find((row) => row.number === thread) ?? null;
}

/** Opens the new thread written from message `item` of the bot's conversation (contract B6), the same draft however often it is opened. */
export function openStart(bot: string, item: number): void {
  const to: PhonePlace = { kind: "start", bot, item };
  usePhone.setState((state) => ({ ...placeFields(state, to), backTrail: trailTo(state, to) }));
}

/** A new thread's first message was taken: its page becomes thread `thread`'s in place, or the conversation while its number is not known. */
export function startSent(bot: string, item: number, thread: number | null): void {
  usePhone.setState((state) => {
    if (state.botOpen !== bot || state.startOpen !== item) return {};
    if (thread !== null) return placeFields(state, { kind: "thread", bot, thread });
    return toTalk(state, bot);
  });
}

/**
 * Thread `thread` left with its one message, whose words ■ put back in the box they were written in: its page becomes the new
 * thread's from message `item` in place, or the bot's conversation; a screen gone elsewhere since stays.
 */
export function threadLeft(bot: string, thread: number, item: number | null): void {
  usePhone.setState((state) => {
    if (state.threadOpen !== thread) return {};
    if (item !== null) return placeFields(state, { kind: "start", bot, item });
    return toTalk(state, bot);
  });
}

/** The page open over `bot`'s conversation gives way to it, a step back to where it was opened from there, so back never walks in circles. */
function toTalk(state: PhoneState, bot: string): Partial<PhoneState> {
  const at = state.backTrail.findLastIndex((place) => place.kind === "bot" && place.id === bot);
  return { ...placeFields(state, { kind: "bot", id: bot }), backTrail: at < 0 ? state.backTrail : state.backTrail.slice(0, at) };
}

/** Shows `bot`'s conversation in place of what stands over it. */
export function backToTalk(bot: string): void {
  usePhone.setState((state) => toTalk(state, bot));
}

/** Opens the bot's threads, from the pill of its conversation. */
export function openBotThreads(bot: string): void {
  const to: PhonePlace = { kind: "threads", bot };
  usePhone.setState((state) => ({ ...placeFields(state, to), backTrail: trailTo(state, to) }));
}

/** `대화에서 보기`: the bot's conversation `thread` at message `item`, lit once; a step back when it was opened from there, so back never walks in circles. */
export function showInTalk(bot: string, thread: number, item: number): void {
  usePhone.setState((state) => {
    const to: PhonePlace = { kind: "bot", id: bot };
    const before = state.backTrail.at(-1);
    const back = before?.kind === "bot" && before.id === bot;
    return { ...placeFields(state, to), backTrail: back ? state.backTrail.slice(0, -1) : trailTo(state, to), talkSeek: seekOf(state, thread, item) };
  });
}

/**
 * A tapped notice of a thread's question (B37): its thread, with the card in sight, once the `bots` frame names it; the 에이전트
 * tab while it does not. A question answered since still opens its thread, found by the number its id carries.
 */
export function openBotAsk(id: string): void {
  usePhone.setState((state) => {
    const unpressed = state.unpressed + 1;
    if (!state.bots) return { tab: "agents", botNoticed: id, settingsOpen: false, unpressed, backTrail: trailTo(state, { kind: "list", tab: "agents" }) };
    const ask = state.bots.asks?.find((one) => one.id === id);
    const thread = ask?.thread ?? askThread(id);
    const bot = ask?.bot ?? state.bots.rows.find((row) => row.number === thread)?.bot;
    if (thread === null || !bot || !state.bots.bots.some((one) => one.id === bot)) {
      return { ...placeFields(state, { kind: "list", tab: "agents" }), unpressed, botNoticed: null };
    }
    // A notice waiting on the frame already recorded where it was tapped from.
    const to = threadPlace(state, bot, thread);
    const backTrail = state.botNoticed !== null ? state.backTrail : trailTo(state, to);
    return { ...placeFields(state, to), unpressed, botNoticed: null, botRefusal: null, backTrail };
  });
}

/** The ids each own kind's notice list holds whole now, for what a notice's line closes by (`ownListedOf`). */
export function ownListed(state: Pick<PhoneState, "notices" | "bots">): OwnListed {
  return ownListedOf(state.notices, state.bots ? state.bots.asks ?? [] : null);
}

const NO_DRAFT: BotDraft = { text: "" };

/** Changes the reply being written to `key`; one left with nothing is let go. */
export function setReplyDraft(key: AgentKey, change: Partial<ReplyDraft>): void {
  usePhone.setState((state) => {
    const tag = keyTag(key);
    const { [tag]: was, ...rest } = state.replyDrafts;
    // Emptied, the box holds none of the words that came back.
    const { text, question, unsent } = { text: "", ...was, ...(change.text === "" ? { unsent: undefined } : {}), ...change };
    return { replyDrafts: text || question || unsent ? Object.fromEntries([...Object.entries(rest), [tag, { text, ...(question ? { question } : {}), ...(unsent ? { unsent } : {}) }]].slice(-REPLY_DRAFTS)) : rest };
  });
}

/** The reply `words` to `key` was taken: they leave its field, what was written after them stays. */
export function replyTaken(key: AgentKey, words: string): void {
  const draft = usePhone.getState().replyDrafts[keyTag(key)];
  if (draft) setReplyDraft(key, { text: draft.text.startsWith(words) ? draft.text.slice(words.length) : draft.text, question: undefined, unsent: undefined });
}

/** What two boxes hold as one, `first`'s words before `then`'s. */
export function joinedDraft(first: BotDraft | undefined, then: BotDraft | undefined): BotDraft {
  return { text: [first?.text, then?.text].filter(Boolean).join("\n"), quote: first?.quote ?? then?.quote, next: first?.next ?? then?.next, bots: [...(first?.bots ?? []), ...(then?.bots ?? [])] };
}

/** Changes what box `box` holds; one left with nothing is let go, so a new thread cleared leaves no line. */
export function setBotDraft(box: string, change: Partial<BotDraft>): void {
  usePhone.setState((state) => {
    const was = state.botDrafts[box] ?? NO_DRAFT;
    const { text, quote, next, bots, unsent } = { ...was, ...(change.text === undefined || change.text === was.text ? {} : { unsent: undefined }), ...change };
    const drafts = { ...state.botDrafts };
    // The bots picked with `@` stay while there are words to hold their names; the send reads which still do (`pickedBots`).
    const picked = text && bots?.length ? { bots } : {};
    if (text || quote || next || unsent) drafts[box] = { text, ...(quote ? { quote } : {}), ...(next ? { next } : {}), ...picked, ...(unsent ? { unsent } : {}) };
    else delete drafts[box];
    return { botDrafts: drafts, botRefusal: state.botRefusal?.box === box ? null : state.botRefusal };
  });
}

/** Opens a mission's page on the missions tab. */
export function openMission(id: string): void {
  const to: PhonePlace = { kind: "mission", id };
  usePhone.setState((state) => ({ ...placeFields(state, to), backTrail: trailTo(state, to) }));
}

/** Opens or closes a fold on the missions tab, on this phone only. */
export function setMissionFold(key: string, open: boolean): void {
  usePhone.setState((state) => {
    const folds = { ...state.missionFolds };
    if (open) folds[key] = true;
    else delete folds[key];
    return { missionFolds: folds };
  });
}

export function setMissionDraft(id: string, text: string): void {
  usePhone.setState((state) => ({ missionDrafts: { ...state.missionDrafts, [id]: text }, missionAnswerError: null }));
}

/** Opens an automation's page, from a bot thread's automation mark, an automation's line of 내 차례 or its notice. */
export function openAutomation(id: string): void {
  // A refusal of a press on this automation's row stays under the page's buttons.
  const to: PhonePlace = { kind: "automation", id };
  usePhone.setState((state) => ({ ...placeFields(state, to), backTrail: trailTo(state, to) }));
}

/** The automation a page shows, from the current list; null once it left. */
export function automationOf(automations: readonly PhoneAutomation[] | null, id: string | null): PhoneAutomation | null {
  return automations?.find((automation) => automation.id === id) ?? null;
}

/** Opens a pull request's page on the PR tab. */
export function openPr(key: string): void {
  const to: PhonePlace = { kind: "pr", key };
  usePhone.setState((state) => ({ ...placeFields(state, to), backTrail: trailTo(state, to) }));
}

/** Opens the changed lines of file `path` of the pull request on view; from another file of it, in that one's place. */
export function openPrFile(path: string): void {
  usePhone.setState((state) => {
    if (state.prOpen === null) return {};
    if (state.prFile !== null) return { prFile: path };
    const to: PhonePlace = { kind: "prFile", key: state.prOpen, path };
    return { ...placeFields(state, to), backTrail: trailTo(state, to) };
  });
}

/** The mission a page shows, from the current record; null once it left the list. */
export function missionOf(missions: readonly PhoneMission[] | null, id: string | null): PhoneMission | null {
  return missions?.find((mission) => mission.id === id) ?? null;
}

/** The agent a detail shows, from the current list; null once it left the list. */
export function agentOf(groups: AgentGroup[] | null, key: AgentKey | null, folded: readonly PhoneAgent[] = []): PhoneAgent | null {
  if (!groups || !key) return null;
  return listedAgents(groups, folded).find((candidate) => sameKey(candidate, key)) ?? null;
}

/** The folded sessions (`folded`) with their children, as `listedAgents` walks a group's. */
export function foldedAgents(folded: readonly PhoneAgent[]): PhoneAgent[] {
  return listedAgents([], folded);
}


/** This computer's own lines, each kind in the group its notice list stands it in, with the words its frames carry (`ownRowsOf`). */
export function useOwnRows(): KindRows[] {
  const notices = usePhone((s) => s.notices);
  const missions = usePhone((s) => s.missions);
  const automations = usePhone((s) => s.automations);
  const bots = usePhone((s) => s.bots);
  return useMemo(() => ownRowsOf(notices, { missions, automations, bots }), [notices, missions, automations, bots]);
}

/** The 에이전트 tab's and the icon's number on one computer: 내 차례's whole count, its core's (`PhoneNotices`); none before its list came. */
export function attentionBadge(notices: PhoneNotices | null): number {
  return notices?.needs_you ?? 0;
}
