// The phone's one session with hided (PRD mobile-companion D-16; mission-127):
// pair with the QR's code or authenticate with the saved computer's
// credential over the encrypted session, which the computer's direct door or
// the relay carries (relaySocket.ts), then keep the list live and retry
// forever after a loss (B23). The page, its script and the service worker are
// the static shell.
//
// A Mac that went to sleep leaves the socket open on the phone, and hided's own
// ping is invisible to the page, so the phone watches its socket itself: one
// timer per connection, below.

import {
  agentWorking,
  ASKS,
  MAX_MESSAGES,
  MAX_UPDATES,
  messageCount,
  automationFailure,
  inputFailure,
  keyTag,
  missionAnswerFailure, missionNetFailure,
  missionMaterialFailure,
  missionReopenFailure,
  ownTarget,
  parseFragment,
  prFailure,
  refusalOf,
  askIdentity, choiceMessage, replyMessage,
  replyProblem,
  sameKey,
  sleepTarget,
  type AgentKey,
  type AutomationAction,
  type DetailTab,
  type LookRow,
  type PhoneAgent,
  type PhoneAutomation,
  type PhoneDecisionView,
  type PhoneMessage,
  type PhoneMission,
  type Notice,
  type ServerFrame,
} from "./protocol";
import { NO_CHOICE, delegateSelection, mayHaveStarted, selectionOf, startFailure, startProblem, type StartChoice } from "./start";
import type { AutomationNotify, AutomationOrigin, AutomationSchedule, AutomationUntil, DeskOutputKind } from "../snapshot";
import type { QueueAction } from "../actions";
import { confirmOf, holds, prHostOf, prOf } from "./prModel";
import { freshCopy, heldOver, CLOSED_SHEET, MAX_WAITING_KEYS, NOTHING_WAITS, agentOf, answerSentFor, applyFrame, applyKept, automationOf, dropUnheard, foldedAgents, followBotAddress, lookOn, openAutomation, openBot, openBotAsk, openMission, openPr, openThread, overAgent, patch, popBack, putLook, REPLY_DRAFTS, replyTaken, resetForHost, setListScope, setReplyDraft, unreadDetail, setTab as setPhoneTab, takesLines, usePhone, withAnswer, type ChoiceState, type LookScope, type ReplyDraft, type StartSheet, type Viewing } from "./store";
import { listOrder, talkOrder } from "./lookPages";
import { dropKept, dropUnlisted, keepLook, listKept, readKept, startKeeping, sweepKept, type KeptBy, type KeptRow } from "./keptStore";
import { dropFrames, FIRST_LISTS_PING, keepFrame, keptFrames, writeKept, type KeptFrame } from "./keptList";
import { bindTalks, keepTalkInSight, settleInSight } from "./keptTalk";
import { awayClock } from "./link";
import { openWebPage, underWebPage } from "./webPage";
import { listScopeOf } from "./gather";
import type { LookContent } from "./lookContent";
import { Acks, ASKS_ACKS } from "./acks";
import { dropTransfer, onLookTransfer } from "./lookTransfer";
import { bindStills, onStillFrame, pumpStills, stillsInterrupted, stillsLost, transferEnded } from "./stills";
import { searching, stepped } from "./sessionFind";
import { tapFelt } from "./appBridge";
import { appHost } from "./appHost";
import { appPushRefused, forgetAppPushResult, syncAppPush } from "./appPush";
import { browserPushResult, forgetPush, forgetPushResult, pushConnected, syncPush } from "./push";
import { RelaySocket, directMayRetry, type PhoneSocket } from "./relaySocket";
import { bindBotThreads, onBotThreadResult, botWay, refuseWaitingBotCalls, resumeBotWords, threadReads } from "./botThreads";
import { bindBoxes, leaveWords, restoreWords } from "./keptBoxes";
import { bindComputerVoice, computerVoiceConnected, computerVoiceLost, onVoiceFrame } from "./computerVoice";
import { bindUploads, dropFiles, dropFilesOf, filesTaken, forgetUploads, messageParts, onAttachAck, hasFiles, replyFiles, REPLY_BAR, reuploadFiles, sendFiles, sentFilesTaken, START_BOX, uploadsConnected, uploadsLost } from "./uploads";
import { followBars, giveBack, openBar } from "./giveBack";
import { answered, keepForLater, nextToGo, notKept, resume, sendAsked, sentFull, takeBack, type Way } from "./later";
import { agentPlace, changed, isCommand, newSentId, pressedAt, sentBox, sessionPlace, sessionShown, taken, withSent, type SentMessage } from "./sentWords";
import { DemoSocket, demoRequested } from "./demoSocket";
import { translate } from "../i18n/translator";
import type { Presence } from "./presence";
import { hostedPhone, PHONE_PROTOCOL, takePairing } from "./relayRuntime";
import { ADD_DEVICE_LINK, HOST_LIST_LINK, hostStore, JOINED_PROTOCOL_KEY, validDirect, validMachine, type PairedHost } from "./hosts";
import type { PairingQr } from "../../../hide-relay-protocol/web";

let relayHost: PairedHost | null = null;
/** The sample host is the socket: no pairing, credential or address is involved (demoSocket.ts). */
let demo = false;
let relayPair: PairingQr | null = null;
export const currentHost = () => relayHost;
function storageFailed(): void { patch({ relayError: "storage" }); }


const RETRY_MS = [1000, 2000, 4000, 8000, 10000];
/** Silence on a live socket before the phone asks hided whether it is there. */
const IDLE_MS = 20_000;
/** How long hided has to answer that question (or send anything) before the socket is given up. */
const REPLY_MS = 10_000;
/** How long a new socket has to say hello; the browser's own connect timeout can take minutes. */
const OPEN_MS = 15_000;

/** Writes to the host store one after another, so a pairing and a refusal that follows it never overtake each other. */
let storing: Promise<unknown> = Promise.resolve();
function persist(write: () => Promise<void>): void {
  storing = storing.then(write).catch(storageFailed);
}

function storeCredential(credential: string | null): void {
  const host = relayHost;
  if (host && credential) { relayHost = { ...host, credential }; const saved = relayHost; persist(() => hostStore().save(saved)); }
  // A revoked device stays listed as disconnected, without the credential it refused.
  else if (host) { relayHost = { ...host, credential: null }; persist(() => hostStore().revoke(host.room)); }
}

let socket: PhoneSocket | null = null;
let credential: string | null = null;
let pairCode: string | null = null;
let attempt = 0;
let retryTimer: number | null = null;
/** Set when hided refused the phone for good: no retry until the page reloads. */
let stopped = false;
/** How long this computer has been out of reach, as every screen says it (`link.ts`): counted while the page is looked at. */
const clock = awayClock((away) => patch({ away }));
/** At most one sleep command from this phone waits for a dispatch answer. */
let sleepTimer: number | null = null;

function clearSleepTimer(): void {
  if (sleepTimer !== null) window.clearTimeout(sleepTimer);
  sleepTimer = null;
}

function failPendingSleep(): void {
  clearSleepTimer();
  const pending = usePhone.getState().sleepAction;
  if (pending?.requestId) patch({ sleepAction: { ...pending, requestId: null, error: true } });
}

/**
 * What the phone knows of one socket's health. Every frame from hided counts as
 * proof it is there, so a busy conversation never pings; after `IDLE_MS` of
 * silence the phone sends `ping` and gives hided `REPLY_MS` to send anything.
 * The longest a silent hided stays shown as connected is therefore
 * `IDLE_MS + REPLY_MS` after its last frame, and `REPLY_MS` after the phone
 * comes back to the foreground. One timer, re-armed for what is left of the
 * wait, so a frame costs one timestamp and no timer.
 */
type Watch = {
  ws: PhoneSocket; ready: boolean; heardAt: number; askedAt: number | null; timer: number | null;
  /** When this phone last sent hided anything on the socket. */
  sentAt: number;
  /** When it last sent something hided is known to have heard: a send that a frame from hided came after, which a dead link never brings. */
  reachedAt: number;
  /** How long hided keeps a connection it hears nothing from, as its hello says (`silent_limit_ms`); null from a computer that does not. */
  silentLimit: number | null;
};
let watch: Watch | null = null;
let pingCounter = 0;
/** When the open computer last said anything, kept past the connection it said it on. */
let heardAt = 0;

function hidden(): boolean {
  return document.visibilityState === "hidden";
}

function armWatch(w: Watch, ms: number): void {
  if (w.timer !== null) window.clearTimeout(w.timer);
  w.timer = window.setTimeout(() => checkWatch(w), ms);
}

function startWatch(ws: PhoneSocket): void {
  stopWatch();
  const now = Date.now();
  const w: Watch = { ws, ready: false, heardAt: now, askedAt: null, timer: null, sentAt: now, reachedAt: now, silentLimit: null };
  watch = w;
  armWatch(w, OPEN_MS);
}

function stopWatch(): void {
  if (watch?.timer != null) window.clearTimeout(watch.timer);
  watch = null;
}

function askHided(w: Watch): void {
  pingCounter += 1;
  w.askedAt = Date.now();
  try {
    w.ws.send(JSON.stringify({ type: "ping", id: pingCounter } satisfies PhoneMessage));
    w.sentAt = w.askedAt;
  } catch {
    lose(w.ws);
    return;
  }
  armWatch(w, REPLY_MS);
}

function checkWatch(w: Watch): void {
  if (watch !== w) return;
  w.timer = null;
  // A hidden page may have been suspended; its silence proves nothing, and the way back asks again. One under the app's own browser
  // still runs and is watched as a seen one, so hided keeps hearing it.
  if (hidden() && !underWebPage()) {
    armWatch(w, IDLE_MS);
    return;
  }
  const now = Date.now();
  if (w.askedAt !== null && w.heardAt >= w.askedAt) w.askedAt = null;
  if (w.askedAt !== null) {
    const left = REPLY_MS - (now - w.askedAt);
    if (left > 0) armWatch(w, left);
    else lose(w.ws);
    return;
  }
  const limit = w.ready ? IDLE_MS : OPEN_MS;
  const quiet = now - w.heardAt;
  // Over the relay hided hears only this phone's frames, so a phone that only listens (a busy list it never presses) sends one well
  // inside hided's limit too; a computer without a limit (older, or a direct socket whose browser answers hided's ping) needs none.
  const unsent = w.ready && w.silentLimit !== null ? sendEvery(w.silentLimit) - (now - w.sentAt) : Infinity;
  const left = Math.min(limit - quiet, unsent);
  if (left > 0) armWatch(w, left);
  else if (dropped(w, now)) replace(w);
  else if (w.ready) askHided(w);
  else lose(w.ws);
}

/**
 * Whether hided has let this socket go by its own rule: it ends a relay connection it heard nothing from for `silentLimit`, and the
 * last thing this phone knows reached it is older than that. A send still unanswered does not count, so a ping into a dead link never
 * makes the socket look heard. Without a limit (an older computer, a direct socket) only an unanswered ping tells.
 */
function dropped(w: Watch, now: number): boolean {
  return w.ready && w.silentLimit !== null && now - w.reachedAt >= w.silentLimit;
}

/** How long a phone that only listens goes without sending: at most its own idle wait, and half of hided's limit, so one ask that
 * is late or lost still leaves a second inside it. */
function sendEvery(silentLimit: number): number {
  return Math.min(IDLE_MS, silentLimit / 2);
}

/** Replaces a socket hided has dropped at once: asking it would only wait out the ping's answer and the retry's delay. */
function replace(w: Watch): void {
  lose(w.ws);
  retryNow();
}

/** Gives up a socket hided no longer answers, without waiting for the browser to close it. */
function lose(ws: PhoneSocket): void {
  if (socket !== ws) return;
  ws.onopen = ws.onmessage = ws.onclose = null;
  try {
    ws.close();
  } catch {
    // Already closing.
  }
  settleLoss(ws, false);
}

/**
 * The phone came back (foreground, network): check at once instead of trusting the last state. A socket hided has dropped
 * (`dropped`) is replaced now, since a page that was suspended cannot tell it from a live one by waiting; any other is asked, so a
 * live slow socket stays.
 */
function wake(): void {
  if (stopped) return;
  if (!watch) {
    retryNow();
  } else if (dropped(watch, Date.now())) {
    replace(watch);
  } else if (watch.ready) {
    askHided(watch);
  } else {
    watch.heardAt = Date.now();
  }
}

export function send(message: PhoneMessage, tap = true): boolean {
  if (!socket || socket.readyState !== WebSocket.OPEN || !usePhone.getState().connected) return false;
  // The computer sends one transfer at a time: a message that ends it puts the picture it cuts off back in line.
  const transfer = transferEnded(message);
  if (transfer) stillsInterrupted();
  try { socket.send(JSON.stringify(message)); if (watch) watch.sentAt = Date.now(); }
  catch { if (socket) lose(socket); return false; }
  if (transfer === "freed") pumpStills();
  if (tap && felt(message)) tapFelt();
  return true;
}

/** Whether a message is what a person sends off for good, which the phone answers with a tap: words, an answer or an approval, a merge. */
function felt(message: PhoneMessage): boolean {
  switch (message.type) {
    case "input": return "text" in message || "choice" in message || "leftover" in message;
    case "queue": return message.action === "send";
    case "bot_thread": return ("send" in message.call && !message.call.send.known) || "deliver" in message.call || "approval" in message.call;
    case "start_agent": case "delegate_pr": case "answer_mission": case "human_turn_done": case "merge_pr": return true;
    default: return false;
  }
}
bindUploads(send);
bindComputerVoice((message) => send(message, false));
bindBotThreads(send, () => newRequestId(), tapFelt);
bindBoxes(keptBy, (requestId) => { notKept(requestId, agentWay); notKept(requestId, botWay); });
followBars();
bindTalks(keptBy, threadReads, () => heardAt);
bindStills(send, () => newRequestId());

function scheduleRetry(): void {
  if (stopped || retryTimer !== null) return;
  const delay = RETRY_MS[Math.min(attempt, RETRY_MS.length - 1)];
  attempt += 1;
  retryTimer = window.setTimeout(() => {
    retryTimer = null;
    connect();
  }, delay! * (0.75 + Math.random() * 0.5));
}

/** Retries at once when the phone comes back (network, foreground). */
function retryNow(): void {
  if (stopped || usePhone.getState().connected) return;
  if (retryTimer !== null) {
    window.clearTimeout(retryTimer);
    retryTimer = null;
  }
  attempt = 0;
  connect();
}

function connect(): void {
  if (stopped) return;
  if (socket && socket.readyState <= WebSocket.OPEN) return;
  // Nothing to present: the unpaired screen stays, no socket is opened.
  if (!demo && !pairCode && !credential) return;
  const first = pairCode ? { client_kind: "phone", pair: pairCode, ...ASKS_ACKS, ...ASKS } : { client_kind: "phone", token: credential, ...ASKS_ACKS, ...ASKS };
  let refused = false;
  const host = relayHost;
  if (!demo && !host) return;
  const ws: PhoneSocket = demo || !host ? new DemoSocket() : new RelaySocket(host, (joined) => {
    if (socket !== ws) return;
    // Another phone protocol: the start page loads the bundle it needs, at what this page was asked to open. The join's answer goes
    // with it, so the start page opens that bundle (or its update screen) at once instead of this one again from the stale saved one.
    stop();
    const query = new URLSearchParams(window.location.search);
    query.delete("connect");
    query.set("host", host.room);
    query.set(JOINED_PROTOCOL_KEY, String(joined));
    window.location.replace(`/?${query}`);
  }, (reason) => {
    if (socket !== ws) return;
    // The relay's day is spent: an upload stops with its own line rather than starting again on every retry.
    if (reason === "daily_limit") uploadsLost(reason);
    if (["connection_limit", "room_limit", "rate_limit", "daily_limit", "frame_limit"].includes(reason)) patch({ relayError: "busy" });
    else if (reason === "unsupported_version") { stopped = true; patch({ screen: "version" }); }
  });
  socket = ws;
  if (!hidden()) clock.lost();
  startWatch(ws);
  ws.onopen = () => {
    ws.send(JSON.stringify(first));
    // hided counts a connection's silence from its first frame, which its hello answers.
    if (watch?.ws === ws) watch.sentAt = Date.now();
  };
  const acks = new Acks();
  /** A View's chunk arrived; only a computer that does not pace by `ack` waits for this confirmation of it. */
  const confirm = (requestId: string, seq: number) => {
    if (!acks.acking) void send({ type: "look_ack", request_id: requestId, seq });
  };
  const read = (event: MessageEvent) => {
    if (watch) {
      heardAt = watch.heardAt = Date.now();
      // A frame from hided after a send means the link carried it.
      watch.reachedAt = watch.sentAt;
    }
    let frame: ServerFrame;
    try {
      frame = JSON.parse(String(event.data)) as ServerFrame;
    } catch {
      return;
    }
    if (frame.type === "refused") {
      refused = true;
      acks.refused();
      onRefused(frame.reason);
      return;
    }
    if (frame.type === "paired") {
      pairCode = null;
      relayPair = null;
      credential = frame.credential;
      storeCredential(frame.credential);
    }
    const by = keptBy();
    if (frame.type === "pong") {
      if (frame.id === FIRST_LISTS_PING) {
        const gone = dropUnheard();
        if (by) dropFrames(by, gone);
        resume(agentWay);
      }
      settleInSight();
      return;
    }
    if (by) keepFrame(by, frame);
    if (frame.type === "hello") {
      acks.hello(frame);
      attempt = 0;
      clock.rest();
      pushConnected();
      if (relayHost) {
        // The join let this bundle in only at its own protocol, so that is the computer's now; the start page opens it there next time.
        // The direct door goes with the hello that names it and is dropped by one that names none (mission-127).
        const direct = frame.direct?.host;
        relayHost = { ...relayHost, protocol: PHONE_PROTOCOL, name: frame.mac_name || relayHost.name, lastSeen: Date.now(), deviceConnect: frame.device_connect === true, machine: validMachine(frame.machine) ? frame.machine : undefined, direct: validDirect(direct) ? direct : undefined };
        patch({ relayError: usePhone.getState().relayError === "loadError" ? "loadError" : null });
        storeCredential(credential);
      }
      if (watch) {
        watch.ready = true;
        watch.silentLimit = typeof frame.silent_limit_ms === "number" && frame.silent_limit_ms > 0 ? frame.silent_limit_ms : null;
      }
      applyFrame(frame);
      if (by && frame.look_code !== true) dropFrames(by, ["usage"]);
      // Something from before this connection stands: the answer says when all of it has been said anew or is gone.
      if (usePhone.getState().unheard.length > 0) send({ type: "ping", id: FIRST_LISTS_PING });
      // A computer that takes no files (an older one, or one put back) keeps none of the bar's.
      computerVoiceConnected(frame.dictation === true);
      if (frame.attachments === true) uploadsConnected();
      else dropFiles();
      reopenDetail();
      renewKeptLook();
      reopenStartSheet();
      reopenPr();
      pumpStills();
      return;
    }
    if (frame.type === "look_head" || frame.type === "look_chunk" || frame.type === "look_end" || frame.type === "look_result") {
      // A kept picture's read is a View's read under the picture's name: its frames are the stills' own.
      if (onStillFrame(frame, confirm)) return;
    }
    if (frame.type === "look_head" || frame.type === "look_chunk" || frame.type === "look_end") {
      const ended = onLookTransfer(frame, confirm);
      settleLook();
      // A read that ended lets the changed files and the pictures waiting behind it go.
      if (ended || frame.type === "look_end") nextLookRead();
      return;
    }
    if (frame.type === "input_result") {
      onInputResult(frame.request_id, frame.ok, frame.reason, frame.queued === true, frame.stands);
      return;
    }
    if (frame.type === "queue_result") {
      // Handed to the core, the next `queue` frame shows what it did; refused, nothing moved and the line says why.
      if (!frame.ok) patch({ inputError: inputFailure(frame.reason) });
      return;
    }
    if (frame.type === "voice_started" || frame.type === "voice_taken" || frame.type === "voice_phrase" || frame.type === "voice_final" || frame.type === "voice_error") {
      onVoiceFrame(frame);
      return;
    }
    if (frame.type === "attach_ack") {
      onAttachAck(frame);
      return;
    }
    if (frame.type === "human_turn_result") {
      onHumanTurnResult(frame.request_id, frame.ok);
      return;
    }
    if (frame.type === "start_result") {
      onStartResult(frame);
      return;
    }
    if (frame.type === "mission_result") {
      onMissionResult(frame);
      return;
    }
    if (frame.type === "pr_result") {
      onPrResult(frame);
      return;
    }
    if (frame.type === "automation_result") {
      onAutomationResult(frame);
      return;
    }
    if (frame.type === "bot_thread_result") {
      onBotThreadResult(frame);
      return;
    }
    if (frame.type === "missions") {
      applyFrame(frame);
      settleMissionReopen();
      return;
    }
    if (frame.type === "automations") {
      applyFrame(frame);
      settleLastAutomation();
      return;
    }
    if (frame.type === "sleep_result") {
      if (usePhone.getState().sleepAction?.requestId === frame.request_id) clearSleepTimer();
      applyFrame(frame);
      return;
    }
    const held = heldUpdates();
    applyFrame(frame);
    // A page the phone held already, from before the conversation was read anew: the one before it is what was asked for.
    if (frame.type === "conversation" && frame.mode === "older" && frame.updates?.length && heldUpdates() === held) loadOlder();
    // The hits are counted: the newest one is shown, where the phone holds it or as the computer brings it.
    if (frame.type === "found") stepFind(1);
    if (frame.type === "looks") forgetUnlisted(frame);
    if (frame.type === "look_result" || frame.type === "look_changes") {
      settleLook();
      nextLookRead();
    }
    if (frame.type === "paired") {
      if (relayHost) void startKeeping(relayHost.room);
      try { patch({ installHint: localStorage.getItem("hide.phone.installed-hint") !== "seen" }); }
      catch { storageFailed(); }
    }
    if (frame.type === "agents") {
      openPending();
      reopenListed();
      resume(agentWay);
    }
    // The pane's line may have room now for what follows (`waitsForRoom`).
    if (frame.type === "queue") {
      if (restOfReply) restOfReply.queued = false;
      sendNext();
    }
    if (frame.type === "queue" || frame.type === "agents") sendRest();
    if (frame.type === "bots") resumeBotWords();
    // Reconcile this phone's receiving choice after hello.
    if (frame.type === "meta") { void syncPush(); void syncAppPush(); }
    if (frame.type === "push_state" && !appHost()) browserPushResult(frame.notifications);
    if (frame.type === "refused_request" && (frame.request === "apns_registration" || frame.request === "fcm_registration")) appPushRefused();
  };
  ws.onmessage = (event) => acks.take(() => read(event), (text) => acknowledge(ws, text));
  ws.onclose = () => settleLoss(ws, refused);
}

/** Sends the computer the count of messages this phone has read (`acks.ts`), which makes room for its next ones. */
function acknowledge(ws: PhoneSocket, ack: string): void {
  if (socket !== ws || ws.readyState !== WebSocket.OPEN) return;
  try {
    ws.send(ack);
    if (watch?.ws === ws) watch.sentAt = Date.now();
  } catch { lose(ws); }
}

/** The socket is gone, closed or given up: the retries go on, and the screen says so by how long it lasts (`link.ts`, B23). */
function settleLoss(ws: PhoneSocket, refused: boolean): void {
  // A socket another one has replaced settles nothing of the new one.
  if (socket !== ws) return;
  socket = null;
  stopWatch();
  const state = usePhone.getState();
  failPendingSleep();
  failLoadingLook();
  uploadsLost(null);
  computerVoiceLost();
  answerWaiting();
  if (state.missionAnswer) patch({ missionAnswer: null, missionAnswerError: { mission: state.missionAnswer.mission, notice: missionAnswerFailure("offline") } });
  if (state.missionReopen) patch({ missionReopen: null, missionAnswerError: { mission: state.missionReopen.mission, notice: missionReopenFailure("offline") } });
  if (lastNow) patch({ missionAnswerError: { mission: lastNow.mission, notice: missionAnswerFailure("offline") } });
  lastNow = null;
  // A choice on its way may have landed: each is answered in the terminal from now on.
  for (const requestId of Object.keys(state.answering)) settleChoice(requestId, false, "uncertain");
  askedInputs.clear();
  keepForLater("agent");
  // A choice and a message say so themselves.
  if (state.pendingInput) patch({ pendingInput: null, ...(state.pendingInput.kind === "choice" || state.pendingInput.kind === "message" ? {} : { inputError: inputFailure("offline") }) });
  if (state.startSheet.pending) patch({ startSheet: { ...state.startSheet, pending: null, error: startFailure("offline") } });
  if (state.prPending) patch({ prPending: null, prNotice: { key: state.prPending.key, notice: prFailure("offline") } });
  if (state.automationPending) patch({ automationPending: null, automationNotice: { id: state.automationPending.id, notice: automationFailure("offline") } });
  if (state.prDelegate?.pending) patch({ prDelegate: { ...state.prDelegate, pending: null, error: startFailure("offline") } });
  const retries = !refused || state.refusal === "mobile_off";
  // The count starts first, so no screen sees this loss at the step the last one ended at.
  if (retries && !hidden()) clock.lost();
  patch({ connected: false, ...NOTHING_WAITS, ...(state.stopWaits ? { inputError: inputFailure("stop_unsent") } : {}) });
  if (retries) scheduleRetry();
}

/**
 * Answers everything still waiting on the socket that is gone, as unsent: the pictures, the bot calls and a card's press. Each holds
 * back the next ask of its kind or name, on this computer or on the one switched to.
 */
function answerWaiting(): void {
  stillsLost();
  refuseWaitingBotCalls();
  for (const [id, answer] of cardCalls) {
    cardCalls.delete(id);
    answer(false);
  }
}

function onRefused(reason: string): void {
  failPendingSleep();
  const refusal = refusalOf(reason);
  if (refusal === "mobile_off") {
    // Mobile was switched off on the Mac: the phone stays paired and keeps retrying (B7).
    clock.refused();
    patch({ refusal: "mobile_off", connected: false });
    return;
  }
  stopped = true;
  clock.rest();
  stopWatch();
  if (refusal === "revoked") {
    credential = null;
    storeCredential(null);
    void forgetPush();
  }
  // What stands over the screens, a kept View and a sent file, is this computer's too: it leaves with them.
  patch({ screen: "refused", refusal, connected: false, keptOpen: null, sentLook: null });
}

function openPending(): void {
  const pending = usePhone.getState().pendingOpen;
  if (!pending) return;
  patch({ pendingOpen: null });
  openNoticed(pending);
}

/**
 * A tapped notification opens what its line opens: an agent as the row does, on 볼 것 while it has a View to look at (B11,
 * status-model.md A View to look at); a Hide Bot thread at its card (PRD Hide Bot 2 B37), a mission's page and an automation's
 * page, as their lines of 내 차례 do; several lines at once open 내 차례 (mission-126). Nobody pressed a row of this page for it, so
 * the screen stands at once (`unpressed`).
 */
export function openNoticed(key: AgentKey): void {
  const own = ownTarget(key);
  patch({ unpressed: usePhone.getState().unpressed + 1 });
  // What a notice opens takes the place of an agent's detail, as it stands over none.
  const open = usePhone.getState().detail;
  if (open && !(own === null && sameKey(open.key, key))) closeDetail();
  if (!own) {
    // A session no frame holds (a thread's mission session past the frame's room, mission-147) opens by its address; the
    // computer says whether it is gone.
    const state = usePhone.getState();
    const listed = agentOf(state.groups, key, state.folded);
    openDetail(key, listed?.mark === "look" ? "looks" : "conversation", listed || !state.groups ? undefined : "");
    return;
  }
  if (own.kind === "list") setPhoneTab("agents");
  else if (own.kind === "bot") openBotAsk(own.id);
  else if (own.kind === "mission") openMission(own.id);
  else openAutomation(own.id);
}

function reopenDetail(): void {
  const detail = usePhone.getState().detail;
  if (!detail) return;
  // A new detail on hided starts the conversation over from its newest page.
  patch({ detail: { ...detail, olderAskedAt: null, moreAskedAt: null, awaits: detail.awaits === "copy" ? "copy" : "held" } });
  send({ type: "open", device_id: detail.key.device_id, pane_id: detail.key.pane_id, view: detail.view, thread: true, background_end: true, turn_end: true });
}

/**
 * A computer whose Hide just started answers an `open` before it has read its panes: the agent is `gone`, and it follows nothing of
 * it since. Its list that then names the agent opens the detail again, once for each such answer.
 */
function reopenListed(): void {
  const { detail, groups, folded } = usePhone.getState();
  if (detail?.rows?.state !== "gone" || !agentOf(groups, detail.key, folded)) return;
  patch({ detail: { ...detail, rows: null } });
  reopenDetail();
}

/**
 * Opens the session of a mission a Hide Bot thread started at the address its core sent on the ask (mission-147),
 * where the phone answers it; false when the open computer sent no such session, which the caller opens the thread for.
 */
export function openFoldedSession(pane: string | undefined, device: string | undefined, name = ""): boolean {
  if (!pane || !device) return false;
  openDetail({ device_id: device, pane_id: pane }, "conversation", name);
  return true;
}

/** Opens a listed or addressed session, keeping a mission session answerable through later bounded frame omissions. */
export function openDetail(key: AgentKey, tab: DetailTab = "conversation", offList?: string): void {
  const state = usePhone.getState();
  if (!state.groups) {
    patch({ pendingOpen: key });
    return;
  }
  // A session of a mission a Hide Bot thread started rides beside the list (`folded`, the computer's fold): it keeps its title so
  // its detail stays answerable after a later frame leaves it out.
  offList ??= foldedAgents(state.folded).find((one) => sameKey(one, key))?.title;
  dropTransfer();
  if (!sameKey(state.detail?.key ?? null, key)) dropFilesOf(REPLY_BAR);
  const { over, backTrail } = overAgent(state, key);
  // The detail is drawn over every page, a thread's 볼 것 among them, and owns the 볼 것 on screen (`lookOn`): a thread's list left up
  // under it, its read just dropped, is closed, so a View pressed in the detail is the agent's.
  patch({ pendingOpen: null, backTrail, detail: { ...unreadDetail(key, tab, offList), ...(over ? { over: true as const } : {}) }, threadLooks: null, inputError: null, pendingInput: null, ...NOTHING_WAITS });
  openBar(key);
  // One the lists do not hold is judged by now, since it is the one on screen.
  resume(agentWay);
  // `thread`: this bundle draws the thread with the desktop's rows; a computer before it ignores the word and sends messages.
  send({ type: "open", device_id: key.device_id, pane_id: key.pane_id, view: "conversation", thread: true, background_end: true, turn_end: true });
}

/**
 * A tab of the detail. Conversation and terminal are what hided reads for the phone, so it is told; 볼 것 is already on its way
 * with the detail and stays the phone's own choice.
 */
export function setTab(tab: DetailTab): void {
  const detail = usePhone.getState().detail;
  if (!detail || (detail.tab === tab && !detail.look)) return;
  if (tab === "looks") {
    patch({ detail: { ...detail, tab } });
    return;
  }
  // Leaving 볼 것 ends a View that is open.
  dropTransfer();
  // A computer that names its sessions answers a return from the terminal even when nothing was said; an older one says nothing then.
  const back = tab === "conversation" && detail.view === "terminal" && detail.session !== undefined && !detail.awaits;
  patch({ detail: { ...detail, tab, view: tab, look: null, ...(back ? { awaits: "view" as const } : {}) } });
  if (detail.view !== tab) send({ type: "view", view: tab });
}

/**
 * A page's back (mission-131): the screen it was opened from on another tab, an agent's detail opened again when that was it; with
 * nothing recorded, the page's own home (`stepBack` in store.ts). Android's back presses the same button.
 */
export function goBack(): void {
  const left = usePhone.getState().detail;
  const place = popBack();
  if (!place) return;
  if (left) letGoOfDetail();
  if (place.kind === "agent") {
    // What it had read stands while the computer sends it again, as after a lost connection.
    dropTransfer();
    patch({ pendingOpen: null, inputError: null, pendingInput: null, ...NOTHING_WAITS });
    openBar(place.key);
    reopenDetail();
  } else if (left) send({ type: "close" });
}

/** What was on its way for the detail that closes is no longer waited for. */
function letGoOfDetail(): void {
  dropTransfer();
  dropFilesOf(REPLY_BAR);
  patch({ inputError: null, pendingInput: null, ...NOTHING_WAITS });
}

export function closeDetail(): void {
  patch({ detail: null });
  letGoOfDetail();
  send({ type: "close" });
}

/** The pairing this page's Views and its boxes' words are kept under: none for the sample host, nor before this phone is let in. */
function keptBy(): KeptBy | null {
  return !demo && relayHost && credential ? { room: relayHost.room, credential } : null;
}

/** The rows the View on screen is one of: an agent's list or a thread's. */
export function lookRows(): readonly LookRow[] {
  const { keptOpen, threadLooks, detail } = usePhone.getState();
  return (keptOpen ? null : threadLooks ? threadLooks.looks : detail?.looks)?.rows ?? [];
}

/**
 * Opens one View full screen and asks hided for its content by id alone (B13, D-16), an agent's or a Hide Bot thread's (`lookOn`). A
 * copy this phone kept shows at once and stays under a read that brings nothing newer, or with no connection to read over; a page on
 * the internet is reached here only by paging, so it says its address and waits for a press (`pressLook`). `drawn` are the Views the
 * conversation it was pressed in draws, in its order; from the 볼 것 list and the tray there are none, and the pages stand as the list does.
 */
export function openLook(row: LookRow, drawn?: readonly string[]): void {
  const on = lookOn();
  if (!on) return;
  const requestId = newRequestId();
  dropTransfer();
  const order = on.look?.order ?? (drawn ? talkOrder(drawn, lookRows()) : listOrder(lookRows(), row));
  const opened = { row, requestId, shown: false, refreshing: false, reading: null, order, copy: freshCopy() };
  if (row.public && row.url) {
    putLook({ ...opened, content: { state: "web", url: row.url, viewId: row.id } });
    pumpStills();
    return;
  }
  const sent = send({ type: "look_open", request_id: requestId, ...on.scope, view_id: row.id });
  const by = keptBy();
  putLook({ ...opened, content: sent || by ? { state: "loading" } : { state: "failed" } });
  if (!by) return;
  void readKept(by, on.scope, row.id).then((kept) => {
    const look = lookOn()?.look;
    if (look?.requestId !== requestId || look.copy.kept) return;
    const waits = look.content.state === "loading";
    const connected = usePhone.getState().connected;
    if (kept && (waits || heldOver(look.content))) {
      putLook({ ...look, content: kept.content, copy: { kept: true, receivedAt: kept.at }, refreshing: waits && sent && connected });
      markLookSeen();
      // The computer came back while the copy was being read, so nothing has asked it for a newer one yet.
      if (!sent && connected) renewKeptLook();
    } else if (waits && !sent) {
      if (connected) openLook(row);
      else putLook({ ...look, content: { state: "failed" } });
    }
  });
}

/**
 * A press on a View, wherever it stands: in the conversation, on the tray's 볼 것 line, on the 볼 것 list. A page on the internet opens in
 * the phone's own browser, back at once to where it was pressed; any other opens in the viewer, whose back returns there too.
 */
export function pressLook(row: LookRow, drawn?: readonly string[]): void {
  if (row.public && row.url) openPublic(row.id, row.url);
  else openLook(row, drawn);
}

/** Opens a page of the internet, which is then seen as one the phone drew is. */
export function openPublic(viewId: string, url: string): void {
  openWebPage(url);
  const on = lookOn();
  if (on) send({ type: "look_seen", ...on.scope, view_id: viewId });
}

/** `⌃` and `⌄` in the viewer's head: another of the Views this one was pressed among, in the order they stood. */
export function pageLook(row: LookRow): void {
  openLook(row);
}

/** What this phone keeps of the open computer, newest first (`KeptLooks.tsx`). */
export function readKeptRows(): Promise<KeptRow[]> {
  const by = keptBy();
  return by ? listKept(by) : Promise.resolve([]);
}

/** A View kept on this phone, opened while its computer is out of reach and no list of it stands (`KeptLooks.tsx`). */
export function openKept(kept: KeptRow): void {
  const look: Viewing = { row: kept.row, requestId: "", content: { state: "loading" }, shown: false, refreshing: false, reading: null, order: [], copy: freshCopy() };
  patch({ keptOpen: { scope: kept.scope, look } });
  openLook(kept.row);
}

/** What the answer to a read leaves: the View seen, and its copy kept, or dropped when the computer says it is gone. */
function settleLook(): void {
  markLookSeen();
  const by = keptBy();
  const on = lookOn();
  const look = on?.look;
  if (!by || !on || !look || look.refreshing || look.reading) return;
  if (GONE.has(look.content.state)) void dropKept(by, on.scope, look.row.id);
  else if (!look.copy.kept && look.copy.receivedAt !== null) void keepLook(by, { scope: on.scope, row: look.row, content: look.content, at: look.copy.receivedAt });
}

/** The answers after which a copy would outlive its View: it cannot be read again, or it is now something this phone draws none of. */
const GONE: ReadonlySet<LookContent["state"]> = new Set(["other", "too_large", "closed", "not_found", "outside_roots", "grant_expired", "file_replaced", "refused"]);

/** A whole list came: the copies of its agent's or thread's Views that it no longer has go. A list past hided's cap leaves some out, so it says nothing of them. */
function forgetUnlisted(frame: Extract<ServerFrame, { type: "looks" }>): void {
  const by = keptBy();
  if (!by || frame.omitted > 0 || ("refused" in frame && frame.refused)) return;
  const scope: LookScope = "thread" in frame ? { thread: frame.thread } : { device_id: frame.device_id, pane_id: frame.pane_id };
  void dropUnlisted(by, scope, frame.views.map((view) => view.id));
}

/** Connected again with a kept copy on screen: it is read anew under it. */
function renewKeptLook(): void {
  const on = lookOn();
  const look = on?.look;
  if (!on || !look?.copy.kept) return;
  const requestId = newRequestId();
  if (send({ type: "look_open", request_id: requestId, ...on.scope, view_id: look.row.id })) putLook({ ...look, requestId, refreshing: true, reading: null });
}

/**
 * Asks for the changed lines of file `file` of the change list on screen, which come to its `code`: held already or on their way,
 * nothing is asked; a read that failed is asked again. The computer sends one read at a time, so files asked together are read one
 * after another. Nothing on a computer that sends no lines (`looksCode`).
 */
export function openLookFile(file: number): void {
  const look = lookOn()?.look;
  if (!look || look.content.state !== "changes" || !look.content.files[file] || !usePhone.getState().looksCode) return;
  const held = look.content.code[file]?.state;
  if (held && !AGAIN.has(held)) return;
  // A kept list is of an earlier look, which the computer no longer holds: asking by it would only be answered to read the list
  // again, so its file says it could not be read, and asking once more reads the list anew.
  if (look.copy.kept && !look.refreshing && held) {
    renewKeptLook();
    return;
  }
  putLook({ ...look, content: { ...look.content, code: { ...look.content.code, [file]: { state: "loading" } } } });
  nextLookRead();
}

/** What a file's lines were answered with that asking again may change. */
const AGAIN: ReadonlySet<LookContent["state"]> = new Set(["failed", "device_unreachable", "budget_spent"]);

/**
 * The computer's one transfer is free: the next changed file waiting is asked, else the next picture. A list the computer no longer
 * holds, or that no longer has the file, is read again whole, since every other place in it is as old.
 */
function nextLookRead(): void {
  const on = lookOn();
  const look = on?.look;
  // A kept list being read anew keeps the computer's one transfer until the new one comes: its files are asked by that one.
  if (on && look?.content.state === "changes" && look.reading === null && !look.refreshing) {
    if (look.copy.kept) {
      failLoadingLook();
      pumpStills();
      return;
    }
    const { list, code } = look.content;
    if (Object.values(code).some((lines) => lines.state === "list_changed")) {
      openLook(look.row);
      return;
    }
    const next = Object.keys(code).map(Number).find((file) => code[file]!.state === "loading");
    if (next !== undefined) {
      const requestId = newRequestId();
      dropTransfer();
      if (send({ type: "look_code", request_id: requestId, ...on.scope, view_id: look.row.id, list, file: next })) putLook({ ...look, reading: { requestId, file: next } });
      else failLoadingLook();
      return;
    }
  }
  pumpStills();
}

/**
 * A page's screen again (B20, B21): the same View under a new request while the screen on view stays, so a refresh that cannot be
 * taken replaces it with the address and the message and one that is taken replaces it with the new one. Without a connection
 * nothing is sent and nothing changes (B45); another kind of View starts over as a new read.
 */
export function refreshLook(): void {
  const on = lookOn();
  const look = on?.look;
  if (!on || !look) return;
  if (look.content.state !== "shot" && look.content.state !== "page") {
    openLook(look.row);
    return;
  }
  if (look.refreshing) return;
  const requestId = newRequestId();
  if (!send({ type: "look_open", request_id: requestId, ...on.scope, view_id: look.row.id })) return;
  dropTransfer();
  putLook({ ...look, requestId, refreshing: true });
}

/** "다시": the same View from the start, under a new request, so nothing of the failed read is reused (B23). */
export function retryLook(): void {
  const row = lookOn()?.look?.row;
  if (row) openLook(row);
}

/** Back to where the View was opened: the list, or the conversation it was pressed in; a read still going is dropped. */
export function closeLook(): void {
  if (!lookOn()?.look) return;
  if (usePhone.getState().threadLooks?.direct && !usePhone.getState().keptOpen) {
    closeThreadLooks();
    return;
  }
  dropTransfer();
  putLook(null);
  pumpStills();
}

/**
 * `볼 것 N` on a Hide Bot thread's head (mission-135): its 볼 것, the Views of what its sessions and its bot made, listed as an
 * agent's are, asked of hided by the thread alone. Asked again while it stays up when the thread's row says its Views moved.
 */
export function openThreadLooks(thread: number): void {
  const { threadLooks: shown, talkLooks } = usePhone.getState();
  // The conversation's own list, when it holds one, stands at once under the read that follows it.
  const held = talkLooks?.thread === thread ? talkLooks.looks : null;
  if (shown?.thread !== thread) patch({ threadLooks: { thread, looks: held, look: null, refused: false } });
  send({ type: "thread_looks", thread });
}

/** A thread's row says its sessions have no View open: nothing of it is listed, and nothing kept of it stays. */
export function noTalkLooks(thread: number): void {
  const { talkLooks } = usePhone.getState();
  if (talkLooks?.thread === thread && talkLooks.looks?.rows.length) patch({ talkLooks: { thread, looks: { rows: [], omitted: 0 } } });
  const by = keptBy();
  if (by) void dropUnlisted(by, { thread }, []);
}

/** The conversation on screen reads its Views, which its replies draw theirs from, and again when its row says they moved. */
export function askTalkLooks(thread: number): void {
  if (usePhone.getState().talkLooks?.thread !== thread) patch({ talkLooks: { thread, looks: null } });
  send({ type: "thread_looks", thread });
}

/**
 * A View pressed in a Hide Bot conversation, on its reply or on the tray's row (mission-135 tray-phone): full screen, its back to
 * the conversation. Its row is the conversation's own list's; one pressed before that list came stands by what the thread's row says
 * of it, and takes the list's facts once it comes (`applyFrame`).
 */
export function openThreadLook(thread: number, view: { id: string; kind: DeskOutputKind; label: string; seen: boolean }): void {
  const { talkLooks } = usePhone.getState();
  const listed = talkLooks?.thread === thread ? talkLooks.looks?.rows.find((row) => row.id === view.id) : undefined;
  if (listed) pressThreadLook(thread, listed);
  else pressThreadLook(thread, { id: view.id, kind: view.kind === "image" ? "image" : view.kind === "page" ? "page" : "doc", name: view.label, unseen: !view.seen, at: Date.now() });
}

export function pressThreadLook(thread: number, row: LookRow, drawn?: readonly string[]): void {
  if (row.public && row.url) {
    openWebPage(row.url);
    send({ type: "look_seen", thread, view_id: row.id });
    return;
  }
  openThreadLooks(thread);
  const { threadLooks } = usePhone.getState();
  if (threadLooks) patch({ threadLooks: { ...threadLooks, direct: true } });
  openLook(row, drawn);
}

/** Back from a thread's 볼 것 to its replies; a View's read still going is dropped. */
export function closeThreadLooks(): void {
  if (usePhone.getState().threadLooks?.look) dropTransfer();
  patch({ threadLooks: null });
  pumpStills();
}

/** A read the lost socket cut off is a failed read, with 다시 (B23). */
function failLoadingLook(): void {
  const look = lookOn()?.look;
  if (look?.refreshing) {
    // The screen on view stays; the refresh that was cut off is simply not coming.
    dropTransfer();
    putLook({ ...look, refreshing: false });
    return;
  }
  if (look?.content.state === "changes") {
    // The list stands; the lines still on their way are each a failed read of their own.
    dropTransfer();
    const code = Object.fromEntries(Object.entries(look.content.code).map(([file, lines]) => [file, lines.state === "loading" ? { state: "failed" as const } : lines]));
    putLook({ ...look, reading: null, content: { ...look.content, code } });
    return;
  }
  if (look?.content.state !== "loading") return;
  dropTransfer();
  putLook({ ...look, content: { state: "failed" } });
}

/**
 * What the phone drew about a View, however much of it: a loading, closed, refused, failed or unreachable screen, or an outside file with no desktop app open to read it, is not that (B24, D-15).
 * A file gone, outside every checkout, or an outside file the desktop app can no longer read is, like one too large: its reason is all there is to see of it, here or on the desktop.
 * A page with no picture is seen only when nothing would draw it later: one with a reason (no desktop app, another computer's window, not drawn yet)
 * is still to be seen, as an outside file with no desktop app is, and the operator acts on the Mac first.
 * Every state answers, so a new one cannot be left out by accident.
 */
const SEEN: Record<LookContent["state"], boolean> = {
  // Its address is not the page: it is seen once it is opened (`openPublic`).
  web: false,
  loading: false, text: true, image: true, changes: true, shot: true, html: true, pdf: true, page: true, other: true, too_large: true, not_found: true, outside_roots: true,
  grant_expired: true, file_replaced: true, no_window: false, closed: false, device_unreachable: false, refused: false, failed: false, budget_spent: false, head_moved: false,
  // A changed file's own: its list is what is seen.
  code: true, binary: true, list_changed: false,
};

function seen(content: LookContent): boolean {
  return content.state === "page" ? content.reason === null : SEEN[content.state];
}

/** The View on screen was opened and the phone drew its answer: it is seen, once, here and on the desktop (B24, D-15). */
function markLookSeen(): void {
  const on = lookOn();
  const look = on?.look;
  if (!on || !look || look.shown || !seen(look.content)) return;
  const sent = send({ type: "look_seen", ...on.scope, view_id: look.row.id });
  if (sent) putLook({ ...look, shown: true });
}

/** Asks for the next page of older rows once per page (B25). */
export function loadMore(): void {
  const detail = usePhone.getState().detail;
  if (!detail?.rows?.more || detail.moreAskedAt === detail.rows.lines) return;
  patch({ detail: { ...detail, moreAskedAt: detail.rows.lines } });
  send({ type: "more" });
}

/** How many updates the open detail holds of its conversation. */
function heldUpdates(): number {
  const conversation = usePhone.getState().detail?.conversation;
  return conversation && conversation !== "none" ? conversation.updates.length : 0;
}

/** Asks for the page of messages before the oldest one held, once per page and up to MAX_MESSAGES and MAX_UPDATES. */
export function loadOlder(): void {
  const detail = usePhone.getState().detail;
  const conversation = detail?.conversation;
  // A copy's cursor is of an earlier reading, so its page before waits for the computer's own.
  if (!detail || !conversation || conversation === "none" || detail.awaits === "copy") return;
  const before = conversation.before;
  if (before === null || messageCount(conversation) >= MAX_MESSAGES || conversation.updates.length >= MAX_UPDATES || detail.olderAskedAt === before) return;
  patch({ detail: { ...detail, olderAskedAt: before } });
  send({ type: "older", before: before - (detail.shift ?? 0) });
}

/**
 * The find bar's search or step (docs/ui-behavior/phone-app.md): a term not searched yet, or one that found nothing, is searched over
 * the whole record by the computer; else the next older hit (`1`) or newer (`-1`) is shown.
 */
export function findInConversation(term: string, by: -1 | 1): void {
  const detail = usePhone.getState().detail;
  if (!detail || !detail.conversation || detail.conversation === "none") return;
  const { find } = detail;
  if (find?.section.term === term && find.section.searching) return;
  if (find?.section.term === term && find.section.total > 0) return stepFind(by);
  if (send({ type: "find", term })) patch({ detail: { ...detail, find: searching(term, find?.press ?? 0) } });
}

function stepFind(by: -1 | 1): void {
  const detail = usePhone.getState().detail;
  if (!detail?.find || detail.find.section.searching || !detail.conversation || detail.conversation === "none") return;
  const { find, ask } = stepped(detail.find, detail.conversation, by);
  if (ask === null) patch({ detail: { ...detail, find } });
  else send({ type: "find", show: ask });
}

/** The find bar closed: nothing is lit, and the conversation stays where the last hit took it (`readLatest`). */
export function endFind(): void {
  const detail = usePhone.getState().detail;
  if (!detail?.find) return;
  send({ type: "find", term: "" });
  patch({ detail: { ...detail, find: null } });
}

/** `최신으로`: the conversation's newest page again, after a hit took it elsewhere. */
export function readLatest(): void {
  send({ type: "find", latest: true });
}

let requestCounter = 0;
type SentReply = { intent: string; files: string[]; requestId: string; key: AgentKey; words: string };
/**
 * The last reply sent to each agent and not yet taken, the newest last and as many as there are drafts: the same words with the same
 * files are the same reply, sent again under the same request id (B27); the files it named, by what was picked, are the ones that
 * leave the bar when it lands.
 */
const sentReplies = new Map<string, SentReply>();

function newRequestId(): string {
  requestCounter += 1;
  const random = new Uint8Array(8);
  crypto.getRandomValues(random);
  return `${Date.now().toString(36)}-${requestCounter}-${Array.from(random, (byte) => byte.toString(16).padStart(2, "0")).join("")}`;
}

/** One sleep command at a time; its answer or the timer settles the pending state. */
function sendSleepCommand(target: string, requestId: string, message: PhoneMessage): void {
  if (usePhone.getState().sleepAction?.requestId) return;
  const sent = send(message);
  patch({ sleepAction: { sleepId: target, requestId: sent ? requestId : null, error: !sent } });
  if (sent) sleepTimer = window.setTimeout(failPendingSleep, 10_000);
}

/** A retry keeps the SleepId; a lost answer never triggers an automatic resend. */
export function actOnSleepingSession(sleepId: string, type: "wake_sleeping_session" | "check_sleeping_session"): void {
  const requestId = newRequestId();
  sendSleepCommand(sleepId, requestId, { type, sleep_id: sleepId, request_id: requestId });
}

/** Wake agent, Retry and Start new session for a pane whose agent sleeps: the desktop's own wake, in the same pane. */
export function wakeAgent(key: AgentKey, fresh = false): void {
  const requestId = newRequestId();
  sendSleepCommand(sleepTarget(key), requestId, { type: "wake_agent", request_id: requestId, device_id: key.device_id, pane_id: key.pane_id, ...(fresh ? { fresh } : {}) });
}

/** What the decision's answer sends: a choice counted from 1, a written line, or the desktop's own "send again" for one typed without confirmation. */
export type MissionAnswerChoice = { option: number } | { text: string } | { resend: true };

/** An answer whose outcome is unknown keeps its request id, so a resend of the same press lands once (B35). */
let lastMissionAnswer: { key: string; requestId: string } | null = null;

/**
 * The operator's answer to a mission's decision: the desktop's `mission_answer`, by request id. The page draws it sent until the core keeps it,
 * refuses it, or asks something else; a refusal the operator can act on comes back on the mission, in the desktop's words.
 */
export function answerMission(mission: PhoneMission, choice: MissionAnswerChoice, words: string): boolean {
  const state = usePhone.getState();
  // One press of this mission at a time; an answer left from another mission's page does not count.
  if (answerSentFor(state.missionAnswer, mission.id)) return false;
  const key = mission.question?.key ?? 0;
  const intent = JSON.stringify([mission.id, key, choice]);
  const requestId = lastMissionAnswer?.key === intent ? lastMissionAnswer.requestId : newRequestId();
  lastMissionAnswer = { key: intent, requestId };
  const sent = send({ type: "answer_mission", request_id: requestId, mission: mission.id, key, ...choice });
  patch(sent
    ? { missionAnswer: { requestId, mission: mission.id, pressed: { key, text: words, failed: mission.answer_failed, resend: "resend" in choice } }, missionAnswerError: null }
    : { missionAnswerError: { mission: mission.id, notice: missionAnswerFailure("offline") } });
  return sent;
}

/**
 * `지금 보내기` for the answer a mission holds and waits to type (mission-149): the desktop's `mission_answer` with `now`,
 * by its own request id. It draws no press of its own: the mission's answer says where it is, and a press that changes
 * nothing changes nothing.
 */
export function answerMissionNow(mission: PhoneMission, key: number): boolean {
  const requestId = newRequestId();
  const sent = send({ type: "answer_mission", request_id: requestId, mission: mission.id, key, now: true });
  lastNow = sent ? { requestId, mission: mission.id } : null;
  patch({ missionAnswerError: sent ? null : { mission: mission.id, notice: missionAnswerFailure("offline") } });
  return sent;
}

/** The last `지금 보내기` sent, so hided's refusal of it is told on its mission's line (review round 2, F6). */
let lastNow: { requestId: string; mission: string } | null = null;

/** Drops the sent answer's own drawing once the core's state stands for it. */
export function settleMissionAnswer(): void {
  patch({ missionAnswer: null });
}

/** The last `자료 요청` sent, so a refusal of it is told on its mission. */
let lastMaterial: { requestId: string; mission: string } | null = null;

/**
 * The decision card's `자료 요청`: one request for the question on the page,
 * which the core turns into one letter to the Conductor however often it is
 * pressed; `material_asked` on the question says it went.
 */
export function askMissionMaterial(mission: PhoneMission): boolean {
  const key = mission.question?.key;
  if (key === undefined) return false;
  const requestId = newRequestId();
  const sent = send({ type: "ask_mission_material", request_id: requestId, mission: mission.id, key });
  lastMaterial = sent ? { requestId, mission: mission.id } : null;
  patch({ missionAnswerError: sent ? null : { mission: mission.id, notice: missionMaterialFailure("offline") } });
  return sent;
}

/** The last choice sent on a safety net card, so hided's refusal of it is told on its card. */
let lastNet: { requestId: string; mission: string } | null = null;

/**
 * A one-press choice on a mission's safety net card (mission-144 E4): the desktop card's own `mission_attention` event, which hided
 * builds from `settle_mission_net` only for a choice the card lists now. The card leaves when the core settles it; a card that moved
 * meanwhile is refused by the core and the next frame draws what stands, and hided's own refusal is told on the card.
 */
export function settleMissionNet(mission: PhoneMission, action: "hand_back" | "resume" | "drop", since: number, node?: string): boolean {
  const requestId = newRequestId();
  const sent = send({ type: "settle_mission_net", request_id: requestId, mission: mission.id, action, since_unix_ms: since, ...(node === undefined ? {} : { node }) });
  lastNet = sent ? { requestId, mission: mission.id } : null;
  patch({ missionNetError: sent ? null : { mission: mission.id, notice: missionNetFailure("offline") } });
  return sent;
}

/**
 * A closed View of the decision on the page, pressed: the Mac opens it again first, as the View of the
 * agent that had it open, and the row's `reopen` then says what became of this press. One at a time.
 */
export function reopenMissionView(mission: PhoneMission, view: PhoneDecisionView): boolean {
  const key = mission.question?.key;
  if (key === undefined || usePhone.getState().missionReopen) return false;
  const requestId = newRequestId();
  const sent = send({ type: "reopen_mission_view", request_id: requestId, mission: mission.id, key, view: view.view });
  patch(sent
    ? { missionReopen: { requestId, mission: mission.id, key, view: view.view }, missionAnswerError: null }
    : { missionAnswerError: { mission: mission.id, notice: missionReopenFailure("offline") } });
  if (sent) watchMissionReopen(requestId);
  return sent;
}

/**
 * The press ends on what the core did, as the missions frame carries it: the row open again opens the
 * agent's 볼 것 (or, with that agent gone, leaves the open row as it is), its own press refused among the
 * row's kept presses, or a question that moved on, says so, and a device that stopped answering says it is
 * out of reach. The core ends a press that never opens anything after its wait, and the phone gives up on
 * one the core never kept after that wait and a margin, so none of these waits for ever.
 */
function settleMissionReopen(): void {
  const { missionReopen: asked, missions } = usePhone.getState();
  if (!asked) return;
  const mission = missions?.find((item) => item.id === asked.mission);
  const row = mission?.question?.key === asked.key ? mission.decision_views?.find((view) => view.view === asked.view) : undefined;
  const fail = (reason: string) => patch({ missionReopen: null, missionAnswerError: { mission: asked.mission, notice: missionReopenFailure(reason) } });
  if (!mission || !row) return fail("gone");
  if (mission.stale) return fail("offline");
  if (!row.closed) {
    patch({ missionReopen: null });
    if (row.pane_id) openDetail({ device_id: row.device_id, pane_id: row.pane_id }, "looks");
    return;
  }
  if (row.reopens?.some((press) => press.request_id === asked.requestId && press.refused)) fail("refused");
}

/** Past the core's own wait (20 s) and a margin, a press the core never kept or never answered for ends as not opened. */
const REOPEN_GIVE_UP_MS = 30_000;
let reopenGiveUp: ReturnType<typeof setTimeout> | null = null;

function watchMissionReopen(requestId: string): void {
  if (reopenGiveUp) clearTimeout(reopenGiveUp);
  reopenGiveUp = setTimeout(() => {
    reopenGiveUp = null;
    const asked = usePhone.getState().missionReopen;
    if (asked?.requestId === requestId) patch({ missionReopen: null, missionAnswerError: { mission: asked.mission, notice: missionReopenFailure("failed") } });
  }, REOPEN_GIVE_UP_MS);
}

function onMissionResult(frame: Extract<ServerFrame, { type: "mission_result" }>): void {
  const asked = usePhone.getState().missionReopen;
  if (asked && frame.request_id === asked.requestId) {
    // Accepted, the press waits for the row; refused by hided, nothing reached the core.
    if (!frame.ok) patch({ missionReopen: null, missionAnswerError: { mission: asked.mission, notice: missionReopenFailure(frame.reason) } });
    return;
  }
  if (lastNet && frame.request_id === lastNet.requestId) {
    const asked = lastNet;
    lastNet = null;
    if (!frame.ok) patch({ missionNetError: { mission: asked.mission, notice: missionNetFailure(frame.reason) } });
    return;
  }
  if (lastNow && frame.request_id === lastNow.requestId) {
    const asked = lastNow;
    lastNow = null;
    if (!frame.ok) patch({ missionAnswerError: { mission: asked.mission, notice: missionAnswerFailure(frame.reason) } });
    return;
  }
  if (lastMaterial && frame.request_id === lastMaterial.requestId) {
    const asked = lastMaterial;
    lastMaterial = null;
    if (!frame.ok) patch({ missionAnswerError: { mission: asked.mission, notice: missionMaterialFailure(frame.reason) } });
    return;
  }
  const sent = usePhone.getState().missionAnswer;
  // Only the answer to the press this page is waiting on.
  if (!sent || frame.request_id !== sent.requestId) return;
  if (!frame.ok) {
    // Nothing reached the core: the text stays in its field and the same press may go again.
    lastMissionAnswer = null;
    patch({ missionAnswer: null, missionAnswerError: { mission: sent.mission, notice: missionAnswerFailure(frame.reason) } });
    return;
  }
  lastMissionAnswer = null;
  const drafts = { ...usePhone.getState().missionDrafts };
  delete drafts[sent.mission];
  patch({ missionDrafts: drafts, missionAnswerError: null });
}

/** What a press on send in the open detail holds: its files, once the computer has every one, and the id the same reply went under before; null when it cannot go, the reason said. */
function pressedReply(text: string) {
  const state = usePhone.getState();
  const detail = state.detail;
  // The files picked on the reply bar, once all are in; a bot box's are its own. This reply takes those of its first message.
  const [first = [], ...more] = messageParts(REPLY_BAR);
  const attached = detail && replyFiles(REPLY_BAR) && replyFiles(REPLY_BAR, first);
  if (!detail || !attached) return null;
  const lines = takesLines(state);
  const problem = replyProblem(text, lines, detail.key, attached.stages.length);
  if (problem) {
    patch({ inputError: inputFailure(problem, lines) });
    return null;
  }
  // The files by what was picked, not by their stages: a file uploaded again after a lost connection is still the same reply's.
  const intent = `${text}\u0000${attached.ids.join(",")}`;
  const tag = keyTag(detail.key);
  const before = sentReplies.get(tag);
  const requestId = before?.intent === intent ? before.requestId : newRequestId();
  sentReplies.delete(tag);
  return { detail, attached, more, intent, tag, requestId, draft: state.replyDrafts[tag] ?? { text } };
}

function rememberReply(tag: string, reply: SentReply): void {
  sentReplies.delete(tag);
  sentReplies.set(tag, reply);
  if (sentReplies.size > REPLY_DRAFTS) sentReplies.delete(sentReplies.keys().next().value!);
}

/**
 * Types a reply over the terminal with Enter after it, with the files on the bar; its words leave the field only once the computer
 * took them (B26, B27, `replyLanded`), since the terminal draws them itself. Files past one message stay on the bar until those before
 * them were taken, and then go by themselves (`sendRest`).
 */
export function sendReply(text: string): boolean {
  if (usePhone.getState().pendingInput) return false;
  const pressed = pressedReply(text);
  if (!pressed) return false;
  const { detail, attached, more, intent, tag, requestId, draft } = pressed;
  rememberReply(tag, { intent, files: attached.ids, requestId, key: detail.key, words: draft.text });
  const sent = send(replyMessage(detail.key, text, requestId, attached.stages));
  restOfReply = sent && more.length > 0 ? { key: detail.key, parts: more, after: requestId, queued: false } : null;
  if (sent) refusalRead(detail.key);
  patch(sent ? { pendingInput: { requestId, kind: "text" }, inputError: null } : { inputError: inputFailure("offline") });
  return sent;
}

/** The files past the reply sent over the terminal, as the messages that carry them: they go in order, each once the one before, sent as `after`, was taken. `queued`: that one went to the pane's line. */
let restOfReply: { key: AgentKey; parts: string[][]; after: string; queued: boolean } | null = null;

/** Sends the next of `restOfReply`, once nothing else is on its way and no files wait in the pane's line, which takes one message's in all. */
function sendRest(): void {
  const { detail, pendingInput, groups, folded } = usePhone.getState();
  if (!restOfReply || pendingInput) return;
  const { key, parts: [ids = [], ...parts], after, queued } = restOfReply;
  if ([...sentReplies.values()].some((reply) => reply.requestId === after)) return;
  if (!sameKey(detail?.key ?? null, key)) {
    restOfReply = null;
    return;
  }
  if (detail?.queue?.lines.some((line) => line.files.length > 0)) return;
  // The line's own frame may come after the answer: until it does, only an agent at rest says it is empty.
  const agent = agentOf(groups, key, folded);
  if (queued && agent !== null && agentWorking(agent)) return;
  const files = replyFiles(REPLY_BAR, ids);
  restOfReply = null;
  if (!files) return;
  const requestId = newRequestId();
  if (files.ids.length > 0) {
    rememberReply(keyTag(key), { intent: `\u0000${files.ids.join(",")}`, files: files.ids, requestId, key, words: "" });
    if (!send(replyMessage(key, "", requestId, files.stages), false)) return;
    patch({ pendingInput: { requestId, kind: "text" } });
  }
  if (parts.length > 0) restOfReply = { key, parts, after: requestId, queued: false };
  if (files.ids.length === 0) sendRest();
}

/**
 * Whether words said to agent `key` now will wait in the computer's line, by the core's own rule (`Queues::route`): while the agent
 * works or others wait before them. One said a moment ago has it at work.
 */
function willWait(key: AgentKey, said: readonly SentMessage[]): boolean {
  const { queues, groups, folded, detail } = usePhone.getState();
  const agent = agentOf(groups, key, folded);
  const queue = sameKey(detail?.key ?? null, key) ? detail?.queue : null;
  return queues && ((agent !== null && agentWorking(agent)) || (queue?.state === "waiting" && queue.lines.length > 0) || said.some((one) => one.place === agentPlace(key) && one.state !== "asks" && !one.shown && !(one.state === "taken" && isCommand(one))));
}

/**
 * Whether `message` waits on this phone for room in its pane's line: it follows another with more files, and files wait there already.
 * The line takes one message's files in all, and a computer that refuses some has let go of them, so they would go up again. Where the
 * line is not read (the detail is closed), it waits until the agent rests.
 */
function waitsForRoom({ follows, to, id, place }: SentMessage): boolean {
  if (!follows || to.kind !== "agent") return false;
  const { queues, detail, sent } = usePhone.getState();
  if (!queues) return false;
  const before = sent.slice(0, sent.findIndex((one) => one.id === id));
  if (!sameKey(detail?.key ?? null, to.key)) return willWait(to.key, before);
  return (detail?.queue?.lines.some((line) => line.files.length > 0) ?? false) || before.some((one) => one.place === place && one.line && one.state === "taken" && one.files.length > 0);
}

/** Words to an agent as `later.ts` asks about and sends them. */
const agentWay: Way = {
  kind: "agent",
  ready: ({ to }) => {
    const { connected, groups, unheard, folded, detail } = usePhone.getState();
    if (to.kind !== "agent" || !connected || !groups || unheard.includes("agents")) return false;
    // One the lists do not hold may only be left out of them, or not be there again yet: it is asked about where the person looks at it.
    return agentOf(groups, to.key, folded) !== null || (unheard.length === 0 && sameKey(detail?.key ?? null, to.key));
  },
  knows: ({ wrote }) => typeof wrote === "string" && wrote === usePhone.getState().inputs,
  ask: ({ id, requestId, stood, to }) => {
    if (to.kind !== "agent" || !send({ type: "input", request_id: requestId, device_id: to.key.device_id, pane_id: to.key.pane_id, known: true, ...(stood ? { stand: stood.said, asks: stood.asks } : {}) })) return false;
    askedInputs.set(requestId, id);
    return true;
  },
  // The computer reads its record for that. One that names no memory is asked nothing.
  stands: () => (usePhone.getState().inputs === null ? false : null),
  line: (message) => {
    const { sent } = usePhone.getState();
    return message.to.kind === "agent" && willWait(message.to.key, sent.slice(0, sent.findIndex((one) => one.id === message.id)));
  },
  back: (place, code, which) => wordsBack(place, code, which),
  send: () => sendNext(),
};
/** The messages asked about, by the request the answer comes under. */
const askedInputs = new Map<string, number>();

/** `보내기` and `되돌리기` on a message that asks (`later.ts`). */
export const sendKept = (id: number): void => sendAsked(id, agentWay);
export const takeKept = (id: number): void => takeBack(id, agentWay);

/**
 * Says `text` in the open conversation (mission-186): the words and files leave the bar at the press and stand at the conversation's
 * end, or in the waiting line where the computer will put them, until its own record shows them (`sentWords.ts`). One pressed while
 * another input is on its way goes once that is answered, in the order pressed (`sendNext`); one not taken comes back (`wordsBack`).
 * With no link the words, and never files, wait on this phone (`later.ts`). Files past what the computer takes at once go right behind
 * as messages of their own, the words with the first, each once the pane's line has room (`waitsForRoom`).
 */
export function sendMessage(written: string): boolean {
  // Blank lines at the end go nowhere: some records keep them and some do not, and what is drawn is what the record will hold.
  const text = written.trimEnd();
  const state = usePhone.getState();
  const place = state.detail && agentPlace(state.detail.key);
  if (!place || sentFull(state, place)) return false;
  if (!state.connected && hasFiles(REPLY_BAR)) {
    patch({ inputError: inputFailure("offline") });
    return false;
  }
  const pressed = pressedReply(text);
  if (!pressed) return false;
  const { detail, attached, more, requestId, draft } = pressed;
  const { key } = detail;
  // What is said goes at the session's end, so the conversation goes back there from where a find took it.
  if (detail.conversation && detail.conversation !== "none" && detail.conversation.apart) readLatest();
  const agent = agentOf(state.groups, key, state.folded);
  const say = (requestId: string, text: string, draft: ReplyDraft, ids: readonly string[], follows = false): number => {
    const id = newSentId();
    const { sent } = usePhone.getState();
    const now: Pick<SentMessage, "state" | "line" | "wrote"> = state.connected ? { state: "waiting", line: willWait(key, sent), wrote: state.inputs } : { state: "later", line: false };
    const message: SentMessage = { ...now, id, requestId, place, stood: typeof detail.said === "string" && detail.asks !== undefined ? { said: detail.said, asks: detail.asks } : null, shown: false, text, files: sendFiles(REPLY_BAR, sentBox(id), ids), ...(follows ? { follows: true as const } : {}), at: pressedAt(), after: sessionPlace(detail, agent?.changed_at_unix_ms ?? null), to: { kind: "agent", key, draft } };
    patch({ sent: withSent(sent, message), inputError: null });
    return id;
  };
  const id = say(requestId, text, draft, attached.ids);
  for (const ids of more) say(newRequestId(), "", { text: "" }, ids, true);
  setReplyDraft(key, { text: "", question: undefined, unsent: undefined });
  sendNext(id);
  return true;
}

/** Another input goes to agent `key`: why the words in its field came back is not said on. */
function refusalRead(key: AgentKey): void {
  if (usePhone.getState().replyDrafts[keyTag(key)]?.unsent) setReplyDraft(key, { unsent: undefined });
}

/** Sends the oldest message that waits, once nothing else is on its way: the computer types one input at a time. `pressed` is the one pressed just now, which the phone answers with a tap. */
function sendNext(pressed: number | null = null): void {
  const { pendingInput, sent } = usePhone.getState();
  const next = nextToGo(sent, "agent", waitsForRoom);
  if (pendingInput || sent.some((one) => one.to.kind === "agent" && one.state === "going") || next?.to.kind !== "agent") {
    if (pressed !== null) tapFelt();
    return;
  }
  const { requestId } = next;
  const { key } = next.to;
  const files = replyFiles(sentBox(next.id));
  if (!files) {
    wordsBack(next.place, "attachment_lost");
    sendNext();
  } else if (send(replyMessage(key, next.text, requestId, files.stages), next.id === pressed)) patch({ pendingInput: { requestId, kind: "message" }, sent: changed(sent, next.id, { state: "going" }) });
  // Else the link is gone, and the message waits for it (`keepForLater`).
}

/** Gives the messages of `place` back to their agent's field (`giveBack`). The same words sent again are the same reply (B27), so one that came back alone, or with only the files that follow it, keeps its request. */
function wordsBack(place: string, code: string | null, which?: (one: SentMessage) => boolean): void {
  const { files, replyDrafts } = usePhone.getState();
  const [first, ...rest] = giveBack(place, code, which);
  if (first?.to.kind !== "agent") return;
  const { requestId } = first;
  const { key, draft } = first.to;
  const tag = keyTag(key);
  if (rest.some((one) => !one.follows) || replyDrafts[tag]?.text || replyDrafts[tag]?.question) return;
  const ids = files.filter((file) => file.box === sentBox(first.id)).map((file) => file.id);
  rememberReply(tag, { intent: `${first.text}\u0000${ids.join(",")}`, files: ids, requestId, key, words: draft.text });
}

/** `×` or `되돌리기` on question `id` agent `key`'s session put to the operator, kept by the computer. */
export function foldSessionAsk(key: AgentKey, id: string, status: "open" | "dismissed"): void {
  send({ type: "session_ask_fold", device_id: key.device_id, pane_id: key.pane_id, id, status });
}

/**
 * A key tapped over the terminal. Keys tapped faster than the computer answers wait in order, at most `MAX_WAITING_KEYS`, and each
 * is sent once the one before it was taken, so `↓ ↓ Enter` picks the row two down however slow the link. Whatever waits is
 * forgotten when one is refused, the connection or the computer changes, or the detail closes or opens another pane, since a key
 * is pressed for the screen it was tapped over. False when it was not taken: something else is on its way, or as many wait as may.
 */
export function sendKey(key: string): boolean {
  const { detail, pendingInput, waitingKeys, stopWaits } = usePhone.getState();
  if (!detail || stopWaits) return false;
  if (!pendingInput) pressKey(detail.key, key, []);
  else if (pendingInput.kind === "key" && waitingKeys.length < MAX_WAITING_KEYS) patch({ waitingKeys: [...waitingKeys, key] });
  else return false;
  return true;
}

/** Sends one key to the open detail's pane and leaves `waiting` behind it, in one change, so nothing else is sent between two of them. */
function pressKey(pane: AgentKey, key: string, waiting: readonly string[]): void {
  const requestId = newRequestId();
  const sent = send({ type: "input", request_id: requestId, device_id: pane.device_id, pane_id: pane.pane_id, key });
  if (sent) refusalRead(pane);
  patch(sent ? { pendingInput: { requestId, kind: "key" }, waitingKeys: waiting, inputError: null } : { pendingInput: null, waitingKeys: [], inputError: inputFailure("offline") });
}

/**
 * ■ (PRD desk-queue B33): the agent's own interrupt keys, typed while it works, and its waiting line paused; a refusal says why.
 * It is never held back by what was pressed before it: the keys that wait are forgotten, and it goes as soon as the one input on
 * its way is answered, taken or refused, or at once when there is none. A second press while one waits or is on its way is the same
 * stop.
 */
export function sendInterrupt(): void {
  const { detail, pendingInput, queues } = usePhone.getState();
  if (!detail || !queues || pendingInput?.kind === "interrupt") return;
  if (pendingInput) patch({ waitingKeys: [], stopWaits: true });
  else pressStop(detail.key, null);
}

/** Sends ■ to the open detail's pane; `said` is the line an input before it left under the bar. */
function pressStop(pane: AgentKey, said: Notice | null): void {
  const requestId = newRequestId();
  const sent = send({ type: "input", request_id: requestId, device_id: pane.device_id, pane_id: pane.pane_id, interrupt: true });
  patch({ ...NOTHING_WAITS, ...(sent ? { pendingInput: { requestId, kind: "interrupt" }, inputError: said } : { inputError: inputFailure("stop_unsent") }) });
}

/** The ■ that waited, once nothing is on its way. */
function sendWaitingStop(): void {
  const { detail, pendingInput, stopWaits, inputError } = usePhone.getState();
  if (detail && stopWaits && !pendingInput) pressStop(detail.key, inputError);
}

/** `그대로 보내기` on the strip over the reply: one Enter where the terminal's input still holds the words it shows; the reply's own words stay. */
export function sendLeftover(text: string): void {
  const state = usePhone.getState();
  const detail = state.detail;
  if (!detail || state.pendingInput) return;
  const requestId = newRequestId();
  const sent = send({ type: "input", request_id: requestId, device_id: detail.key.device_id, pane_id: detail.key.pane_id, leftover: text });
  if (sent) refusalRead(detail.key);
  patch(sent ? { pendingInput: { requestId, kind: "leftover" }, inputError: null } : { inputError: inputFailure("offline") });
}

/** A press on the open detail's waiting words (PRD desk-queue B32): ✕ or `보내기` on line `id`, or the whole line's moves. */
export function sendQueue(action: QueueAction, id?: number): void {
  const state = usePhone.getState();
  const detail = state.detail;
  if (!detail || !state.queues) return;
  const sent = send({ type: "queue", request_id: newRequestId(), device_id: detail.key.device_id, pane_id: detail.key.pane_id, action, ...(id === undefined ? {} : { id }) });
  if (sent) refusalRead(detail.key);
  patch({ inputError: sent ? null : inputFailure("offline") });
}

/**
 * Answers the agent's own ask with one of its choices (Doop 03, 04): the computer types the keys the agent's screen takes for it,
 * only while the agent still asks what the phone showed (`turn`). The choice says sending, then sent until the ask moves on, or
 * why it did not land.
 */
export function sendChoice(choice: string): void {
  const state = usePhone.getState();
  const detail = state.detail;
  const ask = detail?.ask;
  if (!detail || !ask || !ask.answerable || state.pendingInput) return;
  const identity = askIdentity(detail.key, ask);
  // An ask answered, or one whose answer may have landed, is never sent again from here: a second send would be a second press.
  const answered = state.answers[identity];
  if (answered && (answered.state !== "failed" || answered.inTerminal)) return;
  // Room for it first: with every remembered answer still holding an ask that may stand, nothing is sent.
  const sending = withAnswer(state.answers, identity, { choice, state: "sending" });
  if (!sending) {
    patch({ inputError: inputFailure("answers_full") });
    return;
  }
  const requestId = newRequestId();
  const sent = send(choiceMessage(detail.key, ask, choice, requestId));
  if (sent) refusalRead(detail.key);
  patch(
    sent
      ? { pendingInput: { requestId, kind: "choice" }, inputError: null, answering: { ...state.answering, [requestId]: identity }, answers: sending }
      : { answers: withAnswer(state.answers, identity, { choice, state: "failed", notice: inputFailure("offline"), inTerminal: false }) ?? state.answers },
  );
}

/**
 * Settles the choice sent as `requestId` on the ask it was picked on, never on another: sent, or refused with why. One that may
 * have landed (`uncertain`), or that the terminal no longer showed, is answered in the terminal from then on, whatever the phone
 * does next.
 */
function settleChoice(requestId: string, ok: boolean, reason: string | null): void {
  const state = usePhone.getState();
  const identity = state.answering[requestId];
  if (identity === undefined) return;
  const answering = Object.fromEntries(Object.entries(state.answering).filter(([waiting]) => waiting !== requestId));
  const pendingInput = state.pendingInput?.requestId === requestId ? null : state.pendingInput;
  const picked = state.answers[identity];
  if (!picked) {
    patch({ pendingInput, answering });
    return;
  }
  const settled: ChoiceState = ok
    ? { choice: picked.choice, state: "sent" }
    : { choice: picked.choice, state: "failed", notice: inputFailure(reason), inTerminal: reason === "uncertain" || reason === "screen_differs" || reason === "ask_not_shown" };
  // The answer is already kept, so setting it again takes no room.
  patch({ pendingInput, answering, answers: withAnswer(state.answers, identity, settled) ?? state.answers });
}

/**
 * Done on the person's turn `agent` leads with (PRD ask-human B18, B19):
 * hided sends the declaring agent one letter and the turn goes from the
 * list once the Mac says so; a refusal or a lost link says so under it, and
 * the operator presses again. `there` carries it to the computer the row is
 * of, over the line 모든 기기 watches it by, when that is not the open one.
 */
export function finishHumanTurn(agent: Pick<PhoneAgent, "device_id" | "pane_id" | "human_turn">, there?: Presence["finishTurn"]): void {
  const declaration = agent.human_turn?.id;
  const pending = usePhone.getState().humanTurn;
  if (!declaration || (pending?.declaration === declaration && pending.requestId)) return;
  const requestId = newRequestId();
  const done = { type: "human_turn_done", request_id: requestId, device_id: agent.device_id, pane_id: agent.pane_id, declaration } as const;
  const sent = there ? true : send(done);
  patch({ humanTurn: { declaration, requestId: sent ? requestId : null, failed: !sent } });
  if (there) void there(done).then((ok) => onHumanTurnResult(requestId, ok));
}

function onHumanTurnResult(requestId: string | undefined, ok: boolean): void {
  const pending = usePhone.getState().humanTurn;
  if (!pending || pending.requestId !== requestId) return;
  patch({ humanTurn: ok ? null : { ...pending, requestId: null, failed: true } });
}

/** The computer took a reply: its words and files leave the bar, whatever screen stands over it by now. */
function replyLanded(requestId: string): void {
  for (const [tag, reply] of sentReplies) {
    if (reply.requestId !== requestId) continue;
    filesTaken(reply.files);
    replyTaken(reply.key, reply.words);
    sentReplies.delete(tag);
  }
}

/** An input was answered: what waited behind it goes, ■ before the words. */
function onInputResult(requestId: string | undefined, ok: boolean, reason: string | null, queued: boolean, stands?: boolean): void {
  const about = requestId === undefined ? undefined : askedInputs.get(requestId);
  if (requestId !== undefined && about !== undefined) {
    askedInputs.delete(requestId);
    onAsked(about, ok, reason, stands);
    return;
  }
  if (restOfReply && (requestId === undefined || restOfReply.after === requestId)) restOfReply = ok ? { ...restOfReply, queued } : null;
  settleInput(requestId, ok, reason, queued);
  sendWaitingStop();
  sendNext();
  sendRest();
}

/** The computer said whether it has message `id`; of one it is still writing, or cannot tell of, it says that. */
function onAsked(id: number, ok: boolean, reason: string | null, stands?: boolean): void {
  const message = usePhone.getState().sent.find((one) => one.id === id && one.state === "later");
  if (ok && message) settleMessage(message, true, null, message.line);
  answered(id, ok ? "taken" : reason === "not_known" ? "never" : "unknown", agentWay, stands);
}

function settleInput(requestId: string | undefined, ok: boolean, reason: string | null, queued: boolean): void {
  if (requestId !== undefined && requestId in usePhone.getState().answering) {
    settleChoice(requestId, ok, reason);
    return;
  }
  const { pendingInput: pending, sent } = usePhone.getState();
  // One a computer answers without its id is the one waited for.
  const message = sent.find((one) => one.state === "going" && one.to.kind === "agent" && (requestId === undefined ? !pending || pending.kind === "message" : one.requestId === requestId));
  if (message) {
    if (pending?.kind === "message") patch({ pendingInput: null });
    settleMessage(message, ok, reason, queued);
    return;
  }
  if (ok && requestId !== undefined) replyLanded(requestId);
  // A result for a reply or key no longer waited on (its detail closed) is not this one's.
  if (!pending || pending.kind === "choice" || (requestId !== undefined && pending.requestId !== requestId)) return;
  const { detail: open, waitingKeys } = usePhone.getState();
  const [next, ...later] = waitingKeys;
  if (ok && open && next !== undefined) {
    pressKey(open.key, next, later);
    return;
  }
  // Words left in the terminal's input, which the strip over the reply says itself: no line repeats it once the
  // strip stands, and until it does (the detail's next read, a moment later) the line says why the reply stayed.
  const strip = reason === "terminal_empty" || (reason === "terminal_holds" && open?.leftover != null);
  // What was sent took its own line away, so one that stands now came after it: keys the pane did not take (`input_lost`), or, for
  // a stop that was taken, what the input before it was refused with.
  patch({ pendingInput: null, waitingKeys: [], ...(ok || strip ? {} : { inputError: inputFailure(reason, takesLines(usePhone.getState())) }) });
  if (pending.kind === "text") {
    // The computer no longer holds a file the reply named: every file goes up again, and the reply is sent once they are in.
    if (!ok && reason === "attachment_lost") reuploadFiles(REPLY_BAR);
    if (ok) replyLanded(pending.requestId);
  }
}

/** The computer answered a message: taken, it stays without its ring until the record or the waiting line shows it; else its words come back, with what waited behind them. One shown already was typed, whatever the answer says. */
function settleMessage(message: SentMessage, ok: boolean, reason: string | null, queued: boolean): void {
  if (ok || message.shown) {
    sentFilesTaken(sentBox(message.id));
    const { sent, detail } = usePhone.getState();
    const now = taken(sent, message.id, queued);
    // The record may show it already, which only the answer tells for one pressed before anything of it was read.
    const read = message.to.kind === "agent" && sameKey(detail?.key ?? null, message.to.key) ? detail?.conversation : null;
    patch({ sent: read && read !== "none" && message.to.kind === "agent" ? sessionShown(now, message.to.key, read, { anew: false, dropFrom: null }) : now });
    return;
  }
  wordsBack(message.place, reason ?? "unavailable");
}

function reopenStartSheet(): void {
  const state = usePhone.getState();
  if (state.startSheet.open || state.prDelegate) send({ type: "start_sheet", open: true });
}

/** Opens the sheet; hided reads the model catalog while it is open and sends what it lists. */
export function openStartSheet(): void {
  const state = usePhone.getState();
  patch({ startSheet: { ...state.startSheet, open: true, error: null } });
  send({ type: "start_sheet", open: true });
}

/** Closes the sheet and keeps its text. */
export function closeStartSheet(): void {
  const state = usePhone.getState();
  patch({ startSheet: { ...state.startSheet, open: false, error: null } });
  send({ type: "start_sheet", open: false });
}

export function editStartSheet(next: Partial<Pick<StartSheet, "text" | "choice">>): void {
  const state = usePhone.getState();
  patch({ startSheet: { ...state.startSheet, ...next, error: null } });
}

/** A start whose outcome is unknown keeps its request id, so a resend of the same start lands once (B43). */
let lastStart: { key: string; requestId: string; files: readonly string[] } | null = null;

/** Sends the sheet's start; the sheet keeps its text until hided says an agent started (B43, B44). */
export function submitStart(): boolean {
  const state = usePhone.getState();
  const sheet = state.startSheet;
  // The files picked in the sheet, once the computer has every one of them.
  const attached = replyFiles(START_BOX);
  if (sheet.pending || !attached) return false;
  const problem = startProblem(sheet.text, attached.stages.length);
  const selection = selectionOf(state.startCatalog, sheet.choice);
  if (problem || !selection.target) {
    patch({ startSheet: { ...sheet, error: startFailure(problem ?? "unknown_target") } });
    return false;
  }
  // A place that takes no file would start the agent without it.
  if (attached.stages.length > 0 && selection.target.files !== true) return false;
  const key = JSON.stringify([sheet.text, selection.target.id, selection.kind, selection.model, selection.effort, attached.ids]);
  const requestId = lastStart?.key === key ? lastStart.requestId : newRequestId();
  lastStart = { key, requestId, files: attached.ids };
  const sent = send({
    type: "start_agent",
    request_id: requestId,
    text: sheet.text,
    target: selection.target.id,
    kind: selection.kind,
    ...(selection.model ? { model: selection.model } : {}),
    ...(selection.effort ? { effort: selection.effort } : {}),
    ...(attached.stages.length > 0 ? { stages: attached.stages } : {}),
  });
  patch({ startSheet: { ...sheet, pending: sent ? requestId : null, error: sent ? null : startFailure("offline") } });
  return sent;
}

function onStartResult(frame: Extract<ServerFrame, { type: "start_result" }>): void {
  if (onDelegateResult(frame)) return;
  const sheet = usePhone.getState().startSheet;
  // Only the answer to the start this sheet is waiting on.
  if (!sheet.pending || frame.request_id !== sheet.pending) return;
  if (!frame.ok || !frame.device_id || !frame.pane_id) {
    if (!mayHaveStarted(frame.reason)) lastStart = null;
    // The computer no longer holds a file the start named: every file goes up again, and the send can be pressed once they are in.
    if (frame.reason === "attachment_lost") reuploadFiles(START_BOX);
    patch({ startSheet: { ...sheet, pending: null, error: startFailure(frame.reason) } });
    return;
  }
  if (lastStart) filesTaken(lastStart.files);
  lastStart = null;
  // From whichever list it was started, the person stands on the agents' as its row comes in; a sheet closed meanwhile leaves them where they are.
  if (sheet.open) setPhoneTab("agents");
  patch({ startSheet: CLOSED_SHEET, startedAgent: { device_id: frame.device_id, pane_id: frame.pane_id } });
  send({ type: "start_sheet", open: false });
}

/** Reads the card of the page that is open, so the page and its Merge show what the core read for the head now (B39). */
function readOpenPr(lookAgain = false): void {
  const key = usePhone.getState().prOpen;
  if (!key) return;
  send({ type: "read_pr", request_id: newRequestId(), pr: key, ...(lookAgain ? { look_again: true } : {}) });
}

/** After a lost connection the page's card and the hand-over sheet's catalog and feedback are read again. */
function reopenPr(): void {
  readOpenPr();
  const sheet = usePhone.getState().prDelegate;
  if (sheet) readFeedback(sheet.key);
}

/** Opens a pull request's page and asks the core for its card, as the desktop's card does when it opens (B39). */
export function openPrPage(key: string): void {
  openPr(key);
  readOpenPr();
}

/** The desktop's `Look again` after a write GitHub refused. */
export function lookAgainPr(): void {
  readOpenPr(true);
}

/** Opens the merge confirmation for what the page shows now; nothing in it is preselected (B41). */
export function askMerge(): void {
  const { prs, prOpen } = usePhone.getState();
  const pr = prOf(prs?.items ?? null, prOpen);
  const confirm = pr ? confirmOf(pr, prHostOf(pr, prs?.projects ?? [])) : null;
  if (confirm) patch({ prConfirm: confirm, prNotice: null });
}

export function cancelMerge(): void {
  patch({ prConfirm: null });
}

/** A merge whose outcome is unknown keeps its request id, so a resend of the same press reaches GitHub once (B43). */
let lastMerge: { key: string; requestId: string } | null = null;

/** Sends the confirmed merge, for the head and method the confirmation named, when the page still shows them (B41-B43). */
export function confirmMerge(): boolean {
  const state = usePhone.getState();
  const confirm = state.prConfirm;
  if (!confirm || state.prPending) return false;
  const pr = prOf(state.prs?.items ?? null, confirm.key);
  patch({ prConfirm: null });
  if (!pr || !holds(confirm, pr, prHostOf(pr, state.prs?.projects ?? []))) return false;
  const intent = JSON.stringify([confirm.key, confirm.head, confirm.queue ? null : confirm.method]);
  const requestId = lastMerge?.key === intent ? lastMerge.requestId : newRequestId();
  lastMerge = { key: intent, requestId };
  const sent = send({
    type: "merge_pr",
    request_id: requestId,
    pr: confirm.key,
    head: confirm.head,
    ...(confirm.queue || !confirm.method ? {} : { method: confirm.method }),
  });
  patch(sent ? { prPending: { requestId, key: confirm.key }, prNotice: null } : { prNotice: { key: confirm.key, notice: prFailure("offline") } });
  return sent;
}

/** The last press sent, with what it saw of its automation; while that holds, the same press again is the same request. */
let lastAutomation: { id: string; action: AutomationAction; seen: string; requestId: string } | null = null;

/** What a press reads of its automation: the newest run for [지금 실행], the pause for [멈춤] and [다시 켜기]. */
function pressSees(automation: PhoneAutomation | null, action: AutomationAction): string {
  if (action !== "run") return JSON.stringify(automation?.paused ?? null);
  const run = automation?.records.find((record) => record.kind === "run");
  return JSON.stringify(run?.kind === "run" ? run.number : null);
}

/** A list that moved what the last press saw ends it: whoever moved it (this press, the desktop, the CLI), the next press is a new one. */
function settleLastAutomation(): void {
  if (!lastAutomation) return;
  const automation = automationOf(usePhone.getState().automations, lastAutomation.id);
  if (pressSees(automation, lastAutomation.action) !== lastAutomation.seen) lastAutomation = null;
}

/**
 * [지금 실행], [멈춤] or [다시 켜기] from an automation's page or its line of 내 차례 (PRD automations B34): one press at a time, sent again under the same
 * request id while hided has not taken it, so a repeat reaches the core once (B36). What the core did comes back on the automation.
 */
export function pressAutomation(id: string, action: AutomationAction): boolean {
  const state = usePhone.getState();
  if (state.automationPending) return false;
  // Only a press that never landed is sent again under its id: one that took effect, or anything else that moved what it saw,
  // ended it when that list arrived (`settleLastAutomation`).
  const seen = pressSees(automationOf(state.automations, id), action);
  const same = lastAutomation?.id === id && lastAutomation.action === action && lastAutomation.seen === seen;
  const requestId = same ? lastAutomation!.requestId : newRequestId();
  lastAutomation = { id, action, seen, requestId };
  const sent = send({ type: "automation", request_id: requestId, action, id });
  patch(sent ? { automationPending: { requestId, id, action }, automationNotice: null } : { automationNotice: { id, notice: automationFailure("offline") } });
  return sent;
}

/** The answers a card's register or change waits on, by request id; the socket closing answers each no. */
const cardCalls = new Map<string, (ok: boolean) => void>();

/**
 * A bot automation's card pressed on the phone (round-3): a draft registered (`add`, its card naming it) or its 알림 or 끝
 * changed (`edit`). It answers whether the Mac took it; an older Mac refuses it, and what the Mac did shows on the automation.
 */
export function phoneAutomationCall(call: { action: "add"; card: AutomationOrigin; schedule: AutomationSchedule; run_now?: boolean; notify?: AutomationNotify; until?: AutomationUntil | null } | { action: "edit"; id: string; notify?: AutomationNotify; until?: AutomationUntil | null }): Promise<boolean> {
  const requestId = newRequestId();
  return new Promise((resolve) => {
    cardCalls.set(requestId, resolve);
    if (!send({ type: "automation", request_id: requestId, ...call } as PhoneMessage)) {
      cardCalls.delete(requestId);
      resolve(false);
    }
  });
}

/**
 * A once automation's line of 내 차례 opened (mission-104 S-5): its ended run is looked at, so the core takes the line away, as
 * opening that run does on the desktop. Sent once per open beside the page it opens, never queued behind a button's press; one
 * that did not arrive leaves the line, and opening it again sends it again.
 */
export function seeAutomationLook(id: string, run: number): boolean {
  return send({ type: "automation", request_id: newRequestId(), action: "look_seen", id, run });
}

function onAutomationResult(frame: Extract<ServerFrame, { type: "automation_result" }>): void {
  const card = frame.request_id === undefined ? undefined : cardCalls.get(frame.request_id);
  if (card) {
    cardCalls.delete(frame.request_id!);
    card(frame.ok);
    return;
  }
  const pending = usePhone.getState().automationPending;
  // Only the answer to the press the tab is waiting on.
  if (!pending || frame.request_id !== pending.requestId) return;
  // Taken, or refused for a reason a new press would meet again: the next press is a new one.
  if (frame.ok || (frame.reason !== "in_flight" && frame.reason !== "offline")) lastAutomation = null;
  patch({ automationPending: null, automationNotice: frame.ok ? null : { id: pending.id, notice: automationFailure(frame.reason) } });
}

function onPrResult(frame: Extract<ServerFrame, { type: "pr_result" }>): void {
  const state = usePhone.getState();
  if (frame.action === "merge_pr") {
    const pending = state.prPending;
    // Only the answer to the merge this page is waiting on.
    if (!pending || frame.request_id !== pending.requestId) return;
    // The core's own state, on the card, says what GitHub then did; a refusal that sent nothing may go again under a new id.
    if (frame.ok || (frame.reason !== "in_flight" && frame.reason !== "offline")) lastMerge = null;
    patch({ prPending: null, prNotice: frame.ok ? null : { key: pending.key, notice: prFailure(frame.reason) } });
    return;
  }
  if (frame.ok) return;
  if (frame.action === "read_pr" && frame.pr && frame.pr === state.prOpen) {
    patch({ prNotice: { key: frame.pr, notice: prFailure(frame.reason) } });
    return;
  }
  const sheet = state.prDelegate;
  if (frame.action === "read_pr_feedback" && sheet && sheet.feedbackId === frame.request_id) {
    patch({ prDelegate: { ...sheet, feedbackId: null, error: prFailure(frame.reason) } });
  }
}

/** Asks the core to read the failed checks and change requests a hand-over's prompt is made from. */
function readFeedback(key: string): void {
  const requestId = newRequestId();
  const sheet = usePhone.getState().prDelegate;
  if (!sheet || sheet.key !== key) return;
  patch({ prDelegate: { ...sheet, feedbackId: requestId, error: null } });
  send({ type: "read_pr_feedback", request_id: requestId, pr: key });
}

/** Opens the hand-over sheet; hided sends the agent kinds and what the desktop remembers while it is open (B44). */
export function openDelegate(key: string): void {
  if (usePhone.getState().prDelegate?.key === key) return;
  patch({ prDelegate: { key, prompt: "", edited: false, choice: NO_CHOICE, feedbackId: null, pending: null, error: null }, prDelegated: null });
  send({ type: "start_sheet", open: true });
  readFeedback(key);
}

/** Closes the sheet and, unless the start sheet still needs it, the catalog with it. */
export function closeDelegate(): void {
  patch({ prDelegate: null });
  if (!usePhone.getState().startSheet.open) send({ type: "start_sheet", open: false });
}

export function editDelegate(next: Partial<Pick<PrDelegateDraft, "prompt" | "choice">>): void {
  const sheet = usePhone.getState().prDelegate;
  if (!sheet) return;
  patch({ prDelegate: { ...sheet, ...next, edited: sheet.edited || next.prompt !== undefined, error: null } });
}

/** The prompt a finished feedback read made, put in the field while the operator has not typed. */
export function fillDelegatePrompt(prompt: string): void {
  const sheet = usePhone.getState().prDelegate;
  if (!sheet || sheet.edited || sheet.prompt === prompt) return;
  patch({ prDelegate: { ...sheet, prompt } });
}

export function readFeedbackAgain(): void {
  const sheet = usePhone.getState().prDelegate;
  if (sheet) readFeedback(sheet.key);
}

type PrDelegateDraft = { prompt: string; choice: StartChoice };

/** A hand-over whose outcome is unknown keeps its request id, so a resend of the same one starts one agent (B43 for start). */
let lastDelegate: { key: string; requestId: string } | null = null;

/** Sends the hand-over with the sheet's prompt and the agent, model and effort the sheet shows (D-13). */
export function submitDelegate(): boolean {
  const state = usePhone.getState();
  const sheet = state.prDelegate;
  if (!sheet || sheet.pending || !state.startCatalog) return false;
  const problem = startProblem(sheet.prompt);
  if (problem) {
    patch({ prDelegate: { ...sheet, error: startFailure(problem) } });
    return false;
  }
  const selection = delegateSelection(state.startCatalog, sheet.choice, prOf(state.prs?.items ?? null, sheet.key)?.project ?? "");
  const key = JSON.stringify([sheet.key, sheet.prompt, selection.kind, selection.model, selection.effort]);
  const requestId = lastDelegate?.key === key ? lastDelegate.requestId : newRequestId();
  lastDelegate = { key, requestId };
  const sent = send({
    type: "delegate_pr",
    request_id: requestId,
    pr: sheet.key,
    prompt: sheet.prompt,
    kind: selection.kind,
    ...(selection.model ? { model: selection.model } : {}),
    ...(selection.effort ? { effort: selection.effort } : {}),
  });
  patch({ prDelegate: { ...sheet, pending: sent ? requestId : null, error: sent ? null : startFailure("offline") } });
  return sent;
}

/** hided's answer to a hand-over: the sheet closes on a start and keeps its prompt on a refusal. */
function onDelegateResult(frame: Extract<ServerFrame, { type: "start_result" }>): boolean {
  const sheet = usePhone.getState().prDelegate;
  if (!sheet?.pending || frame.request_id !== sheet.pending) return false;
  if (!frame.ok) {
    if (!mayHaveStarted(frame.reason)) lastDelegate = null;
    patch({ prDelegate: { ...sheet, pending: null, error: startFailure(frame.reason) } });
    return true;
  }
  lastDelegate = null;
  patch({ prDelegate: null, prDelegated: sheet.key });
  if (!usePhone.getState().startSheet.open) send({ type: "start_sheet", open: false });
  return true;
}

/** The user tapped Connect on the pairing screen (B11). */
export function pairNow(): void {
  if (!relayPair) return;
  pairCode = relayPair.code;
  stopped = false;
  connect();
}

/** Reads the page address and starts: the sample host, or a pairing or saved computer the start page opened (B11-B13). */
export function start(): void {
  if (demoRequested()) { startDemo(); return; }
  void startRelay();
}


/**
 * The sample host: the app opens on its list as for a paired host, over a socket that sends sample data. Nothing is paired, so
 * nothing is stored; leaving goes back to the first screen, which has no memory of the visit.
 */
function startDemo(): void {
  demo = true;
  stopped = false;
  document.documentElement.dataset.phoneDemo = "true";
  patch({ demo: true, screen: "app", macName: translate("mobile.demo.host") });
  connect();
}

/** The sample host's way out: the first screen or the list of computers, never one of them, or its real QR scan and paste flow. */
export function leaveDemo(connectReal = false): void {
  stop();
  window.location.assign(connectReal ? ADD_DEVICE_LINK : HOST_LIST_LINK);
}

async function startRelay(): Promise<void> {
  // The page's own listeners first: a notification that names another computer while this load still reads is the newer ask, and
  // wins, so whatever this load would have shown (a pairing, a saved computer, a failure) is dropped, and the page it opened lives on.
  listenToPage();
  const ask = ++asked;
  try {
    let pair: PairingQr | null;
    try { pair = await takePairing(); }
    catch { if (ask === asked) patch({ screen: "unpaired", relayError: "qrError" }); return; }
    if (ask !== asked) return;
    relayPair = pair;
    const query = new URLSearchParams(window.location.search);
    openAsked(query);
    if (pair) {
      relayHost = { room: pair.room, noiseKey: pair.noise_key, name: pair.name,
        credential: null, protocol: PHONE_PROTOCOL, lastSeen: null };
      patch({ screen: "pair", macName: pair.name, room: pair.room });
      if (query.get("connect") === "1") pairNow();
    } else {
      const saved = await hostStore().list();
      const host = saved.find((one) => one.room === query.get("host"));
      if (ask !== asked) return;
      if (!host) { window.location.replace("/"); return; }
      const kept = await keptOf(host);
      if (ask !== asked) return;
      enter(host, kept);
      void sweepKept(saved.filter((one) => one.credential).map((one) => one.room));
    }
  } catch { if (ask === asked) patch({ screen: "unpaired", relayError: "storage" }); }
}

/** What the hosted page follows for as long as it is open: the network, the foreground, leaving, and Back between computers. */
function listenToPage(): void {
  // The open bot and thread follow into the address, which a reload opens again (`openAsked`).
  usePhone.subscribe(followBotAddress);
  // A network change ends every direct door's rest after a failure: the next attempt tries it first again.
  window.addEventListener("online", () => { directMayRetry(); wake(); });
  window.addEventListener("offline", () => { if (socket) lose(socket); });
  document.addEventListener("visibilitychange", () => {
    if (hidden()) {
      // The way back starts a count of its own: how long nobody looked is not how long the person has waited.
      if (!usePhone.getState().connected && usePhone.getState().refusal !== "mobile_off") { clock.rest(); patch({ away: "retrying" }); }
      writeKept();
      keepTalkInSight();
      return;
    }
    directMayRetry();
    wake();
    // Only while a connection is being made: a page that waits for a press, as a pairing does before 연결, has lost nothing.
    if (socket && !usePhone.getState().connected) clock.lost();
  });
  window.addEventListener("pagehide", stop);
  window.addEventListener("pageshow", (event) => { if (event.persisted) window.location.reload(); });
  // Back and forward between computers this page switched to in place follow the address as a load of it would.
  window.addEventListener("popstate", () => {
    const query = new URLSearchParams(window.location.search);
    if (query.get("host") === relayHost?.room) { asked += 1; return; }
    void keptHost(query.get("host")).then((found) => {
      if (found !== undefined) { if (found) switchTo(found.host, query, found.kept); else window.location.reload(); }
    });
  });
}

/** What a start-page address asks to open once its computer is on screen: an agent (`open`), an automation, a mission or a bot's room. */
function openAsked(query: URLSearchParams): void {
  const tag = query.get("open");
  if (tag) {
    const { open } = parseFragment(`#open=${encodeURIComponent(tag)}`);
    if (open) openNoticed(open);
  }
  // Another computer's automation that stopped for a person, pressed in the gathered view, opens on its page here.
  const automation = query.get("automation");
  if (automation) openAutomation(automation);
  // Likewise another computer's mission that is its own 내 차례 item.
  const mission = query.get("mission");
  if (mission) openMission(mission);
  // And another computer's bot, pressed in the 에이전트 tab's bot section, opens its room here (mission-131); a reload opens
  // the room or the thread left open (`followBotAddress`, mission-135).
  const bot = query.get("bot");
  const thread = Number(query.get("thread"));
  if (bot) {
    if (Number.isSafeInteger(thread) && thread > 0) openThread(bot, thread);
    else openBot(bot);
  }
}

/** The last list this phone kept of `host`, read before the page is put on it so both are drawn at once. */
async function keptOf(host: PairedHost): Promise<KeptFrame[]> {
  return host.credential ? keptFrames({ room: host.room, credential: host.credential }) : [];
}

/** Connects this page to a saved computer, on its last list (`kept`): the one path a page load and an in-place switch take. */
function enter(host: PairedHost, kept: readonly KeptFrame[]): void {
  relayHost = host;
  credential = host.credential;
  // A revoked device opened from a link or a notification says so without dialing it.
  if (!credential) { stopped = true; patch({ screen: "refused", refusal: "revoked" }); return; }
  stopped = false;
  attempt = 0;
  applyKept(kept);
  patch({ screen: "app", macName: host.name, room: host.room });
  void restoreWords().then(() => { resume(agentWay); resumeBotWords(); });
  connect();
}

/**
 * Puts another saved computer on this page in place of the open one, as a load of its address would but without loading the page:
 * this connection ends (a late frame of it reaches nothing), every request and read it carried is forgotten, the store starts over
 * from nothing of the old computer, and the new one is entered. A computer of another phone protocol is found at its join, before
 * anything is sent, and loads the start page then (`connect`).
 */
function switchTo(host: PairedHost, query: URLSearchParams, kept: readonly KeptFrame[]): void {
  leaveHost(listScopeOf(query));
  openAsked(query);
  enter(host, kept);
}

/** Leaves the open computer with nothing of it in this page: what `switchTo` ends and forgets before the next one is entered. */
export function leaveHost(listScope: "all" | "one"): void {
  stop();
  // A pairing this page was making is the computer before's: its one-time code never reaches the next one.
  relayPair = null;
  pairCode = null;
  relayHost = null;
  credential = null;
  attempt = 0;
  forgetRequests();
  dropTransfer();
  answerWaiting();
  forgetUploads();
  leaveWords();
  forgetPushResult();
  forgetAppPushResult();
  resetForHost(listScope);
}

/** The wait for an agent this phone just started to appear in the list. */

/** The requests of the computer that was open: an answer to one of them can no longer come, and a resend of one must not reach another. */
function forgetRequests(): void {
  sentReplies.clear();
  restOfReply = null;
  askedInputs.clear();
  lastMissionAnswer = null;
  lastMaterial = null;
  lastNow = null;
  lastStart = null;
  lastMerge = null;
  lastAutomation = null;
  lastDelegate = null;
  if (reopenGiveUp) clearTimeout(reopenGiveUp);
  reopenGiveUp = null;
}

/**
 * Opens a start-page address (`hostLink`, `missionLink`, `automationLink`, `botLink`, `pushOpenAddress`). A computer this phone keeps opens on this
 * page, in place; anything else (the sample, a computer it no longer keeps, a page opened from a QR) goes through the start page.
 * The address stays the computer's, so a reload or a shared link opens the same one, and Back returns to the one before.
 */
export function openAddress(address: string): void {
  const query = new URL(address, window.location.href).searchParams;
  const room = query.get("host");
  if (!hostedPhone() || demo || relayPair || !room) { window.location.assign(address); return; }
  if (room === relayHost?.room) {
    // The open computer: what the address asks of it, in front of any detail, or its list.
    asked += 1;
    if (!query.has("open")) { if (usePhone.getState().detail) closeDetail(); setPhoneTab("agents"); setListScope(listScopeOf(query)); }
    openAsked(query);
    return;
  }
  void keptHost(room).then((found) => {
    if (found === undefined) return;
    if (!found) { window.location.assign(address); return; }
    window.history.pushState(null, "", `${window.location.pathname}?${query}`);
    switchTo(found.host, query, found.kept);
  });
}

/** Every ask for a computer, counted: the saved list is read before one is entered, and an ask made meanwhile replaces it. */
let asked = 0;

/** The saved computer `room` names with its last list, null when this phone keeps none (or cannot read which it keeps), undefined when a newer ask came first. */
async function keptHost(room: string | null): Promise<{ host: PairedHost; kept: KeptFrame[] } | null | undefined> {
  const ask = ++asked;
  const host = await hostStore().list().then((hosts) => hosts.find((saved) => saved.room === room) ?? null, () => null);
  const kept = host ? await keptOf(host) : [];
  if (ask !== asked) return undefined;
  return host ? { host, kept } : null;
}

/** End timers and sockets before a host switch; no pending command crosses hosts. */
export function stop(): void {
  stopped = true;
  clock.rest();
  writeKept();
  keepTalkInSight();
  if (retryTimer !== null) window.clearTimeout(retryTimer);
  retryTimer = null;
  clearSleepTimer();
  stopWatch();
  if (socket) { socket.onopen = socket.onmessage = socket.onclose = null; socket.close(); socket = null; }
}
