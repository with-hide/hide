// Notifications on the phone (PRD mobile-companion D-19, D-20, D-21, B30,
// B34): permission is asked only when the user turns on the phone switch, the
// subscription is registered over /ws and never over another path, a phone
// that turned notifications back on in the OS subscribes again when the app
// opens, and a revoked phone drops its local subscription.

import { create } from "zustand";
import { translate } from "../i18n/translator";
import { attentionReasonText } from "../missions";
import { MISSION_ATTENTION_REASONS, SCREEN_ASKS } from "../snapshot";
import { NOTICE_OPENS, staleTags, type AgentGroup, type OwnListed, type PhoneMessage } from "./protocol";
import { patch, usePhone } from "./store";
import { send, currentHost } from "./connection";
import { serviceWorkerAllowed } from "./appHost";
import { dropHostPush, hostStore, registerHostPush } from "./hosts";

export function pushSupported(): boolean {
  return serviceWorkerAllowed() && "PushManager" in window && "Notification" in window;
}

export function permission(): NotificationPermission | "unsupported" {
  return "Notification" in window ? Notification.permission : "unsupported";
}

function applicationServerKey(base64url: string): Uint8Array<ArrayBuffer> {
  const base64 = base64url.replace(/-/g, "+").replace(/_/g, "/");
  const binary = atob(base64 + "=".repeat((4 - (base64.length % 4)) % 4));
  const bytes = new Uint8Array(new ArrayBuffer(binary.length));
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return bytes;
}

async function registration(host = currentHost()): Promise<ServiceWorkerRegistration | null> {
  if (!serviceWorkerAllowed()) return null;
  try {
    if (!host || usePhone.getState().relayError === "storage") return null;
    const worker = await registerHostPush(host.room);
    if (worker.active) return worker;
    const pending = worker.installing ?? worker.waiting;
    if (!pending) return null;
    await new Promise<void>((resolve, reject) => {
      const timeout = window.setTimeout(() => { pending.removeEventListener("statechange", changed); reject(new Error("worker_timeout")); }, 15_000);
      const changed = () => {
        if (pending.state !== "activated" && pending.state !== "redundant") return;
        clearTimeout(timeout); pending.removeEventListener("statechange", changed);
        if (pending.state === "activated") resolve(); else reject(new Error("worker_failed"));
      };
      pending.addEventListener("statechange", changed);
      changed();
    });
    return worker;
  } catch {
    return null;
  }
}

/**
 * Gives the service worker the words a notification body starts with, in
 * the language in effect; it keeps them so a closed app still notifies in it.
 */
export async function postWords(worker: ServiceWorkerRegistration | null = null): Promise<void> {
  worker ??= await registration();
  const statusWords = Object.fromEntries((["question", "approval", "error", "working", "done", "idle", "unknown", "waiting", "stopped", "unfinished"] as const).map((code) => [`status_${code}`, translate(`agents.status.${code}`)]));
  // A subject's words keep their `{{count}}` for the worker to fill: an interpolation marker no catalog uses leaves it as written.
  const keepMarkers = (key: Parameters<typeof translate>[0]) => translate(key, { interpolation: { prefix: "\u0000", suffix: "\u0000" } });
  const planReview = translate("plan.askReview", { count: 0, interpolation: { prefix: "\u0000", suffix: "\u0000" } });
  // A mission node raised to the operator is worded by why, the node's title put before it by the worker (PRD mission-node-simple B14).
  const attentionWords = Object.fromEntries(MISSION_ATTENTION_REASONS.map((reason) => [`subject_mission_attention_${reason}`, attentionReasonText(reason, null, translate)]));
  // A stop on a screen only a person ends is worded by what stopped it.
  const screenWords = Object.fromEntries(SCREEN_ASKS.map((asks) => [`subject_screen_${asks}`, translate(`agents.screen.${asks}`)]));
  worker?.active?.postMessage({ type: "words", words: { needs_you: translate("taskLens.group.needs_you"), done: translate("taskLens.group.done"), observer_unconfirmed: translate("mobile.notice.observerUnconfirmed"), letter_undelivered: translate("mobile.notice.letterUndelivered"), phone_paired: translate("mobile.notice.phonePaired"), notice_batch_title: keepMarkers("mobile.notice.batchTitle"), notice_batch_body: keepMarkers("mobile.notice.batchBody"), subject_plan_review: planReview, subject_mission_decision: translate("mission.askDecision"), subject_mission_attention: translate("mission.attention"), subject_input_unconfirmed_brief: translate("agents.input.brief"), subject_input_unconfirmed_letter: translate("agents.input.letter"), subject_input_unconfirmed_brief_held: translate("agents.input.briefHeld"), subject_input_unconfirmed_letter_held: translate("agents.input.letterHeld"), subject_human_turn: translate("agents.human.mark"), subject_human_turn_auth: translate("agents.human.auth"), subject_human_turn_permission: translate("agents.human.permission"), subject_human_turn_install: translate("agents.human.install"), subject_child_unanswered: keepMarkers("agentSessions.ask.childUnanswered"), subject_child_unanswered_here: keepMarkers("agentSessions.ask.childUnansweredHere"), ...attentionWords, ...screenWords, ...statusWords, status_look: translate("agents.mark.look") } });
}

const PREF_KEY = "hide.phone.web-push";

function readPreference(): { enabled: boolean; kept: boolean } {
  // No saved choice keeps the existing permission-based behavior on upgrade.
  try { return { enabled: localStorage.getItem(PREF_KEY) !== "off", kept: true }; }
  catch { return { enabled: true, kept: false }; }
}

export const useBrowserPush = create(() => ({ ...readPreference(), permission: permission(), asking: false, stopping: false, failure: null as "on" | "off" | null }));
const setPush = useBrowserPush.setState;

function choose(enabled: boolean): void {
  let kept = true;
  try { localStorage.setItem(PREF_KEY, enabled ? "on" : "off"); } catch { kept = false; }
  setPush({ enabled, kept, failure: null });
}

function enabled(): boolean {
  if (!useBrowserPush.getState().kept) return useBrowserPush.getState().enabled;
  try { return localStorage.getItem(PREF_KEY) === "off" ? false : useBrowserPush.getState().enabled; }
  catch { return useBrowserPush.getState().enabled; }
}

/** Another computer is on the page: a registration the last one refused is its own; a cleanup that failed for every computer stays. */
export function forgetPushResult(): void {
  if (useBrowserPush.getState().failure === "on") setPush({ failure: null });
}

/** Re-read browser permission and this browser's choice when Settings becomes visible. */
export function refreshBrowserPush(): void {
  // A successful read cannot undo a choice whose write failed in this page.
  if (useBrowserPush.getState().kept) {
    const saved = readPreference();
    setPush(saved.kept ? saved : { kept: false });
  }
  setPush({ permission: permission() });
}

// One subscription attempt and one coalesced follow-up, never a queue per meta frame.
let subscribing: Promise<boolean> | null = null;
let followUp = false;
let stopping: Promise<void> | null = null;

async function unsubscribe(subscription: PushSubscription | null | undefined): Promise<void> {
  if (subscription && !(await subscription.unsubscribe())) throw new Error("unsubscribe_failed");
}

/**
 * Whether this connection's computer was given this phone's subscription with what it opens. A subscription made before
 * the phone said `opens` was never given again, so the first sync of each connection gives it once (`pushConnected`).
 */
let given = false;

/** A new connection's hello: its computer is told this phone's subscription again at the next sync. */
export function pushConnected(): void {
  given = false;
}

/** The message that gives the computer this phone's Web Push subscription and the notices it opens. */
function subscriptionMessage(endpoint: string, p256dh: string, auth: string): PhoneMessage {
  return { type: "push_subscription", subscription: { endpoint, keys: { p256dh, auth } }, opens: NOTICE_OPENS };
}

async function subscribe(): Promise<boolean> {
  const host = currentHost();
  const key = usePhone.getState().vapidKey;
  if (subscribing) {
    followUp = true;
    return subscribing;
  }
  const current = () => enabled() && permission() === "granted" && usePhone.getState().connected && currentHost() === host && usePhone.getState().vapidKey === key;
  const result = (async () => {
    let owned: PushSubscription | null = null;
    try {
      // An older Off must finish before a newer On can create a subscription.
      if (stopping) await stopping;
      const worker = await registration(host);
      if (!key || !worker || !current()) return false;
      const wantedKey = applicationServerKey(key);
      const subscription = await worker.pushManager.getSubscription();
      if (!current()) return false;
      const previousKey = subscription?.options?.applicationServerKey;
      const sameKey = previousKey && previousKey.byteLength === wantedKey.length && new Uint8Array(previousKey).every((byte, index) => byte === wantedKey[index]);
      // A valid existing subscription belongs to its host, not this attempt. It is given again as it is once a connection,
      // so the computer learns what this phone opens (`opens`), which an older phone's registration did not say; the
      // computer keeps the same subscription and nothing is asked of the browser.
      if (subscription && usePhone.getState().notifications === "on" && sameKey) {
        void postWords(worker);
        const json = subscription.toJSON();
        if (!given && json.endpoint && json.keys?.p256dh && json.keys.auth) given = send(subscriptionMessage(json.endpoint, json.keys.p256dh, json.keys.auth));
        return true;
      }
      // unasked also covers 404/410: never register that expired endpoint again.
      await unsubscribe(subscription);
      if (!current()) return false;
      owned = await worker.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: wantedKey });
      // Off, revoke or a host switch can win while the browser makes the subscription.
      if (!current()) return false;
      const json = owned.toJSON();
      if (!json.endpoint || !json.keys?.p256dh || !json.keys.auth) return false;
      void postWords(worker);
      const sent = send(subscriptionMessage(json.endpoint, json.keys.p256dh, json.keys.auth));
      if (sent) { owned = null; given = true; }
      return sent;
    } catch {
      return false;
    } finally {
      // Until the registration is sent, every exit still owns the new subscription.
      if (owned) {
        try { await unsubscribe(owned); }
        catch { if (!enabled()) setPush({ failure: "off" }); }
      }
    }
  })();
  subscribing = result;
  try {
    const sent = await result;
    if (!sent && current()) setPush({ failure: "on" });
    return sent;
  } finally {
    subscribing = null;
    if (followUp) { followUp = false; void syncPush(); }
  }
}

/** The phone's switch is the only place that asks browser permission. */
export async function enableNotifications(): Promise<void> {
  if (!pushSupported() || useBrowserPush.getState().asking || useBrowserPush.getState().stopping) return;
  setPush({ asking: true, failure: null });
  try {
    const answer = await Notification.requestPermission();
    setPush({ permission: answer });
    if (answer === "granted") {
      choose(true);
      await subscribe();
    } else {
      choose(false);
      send({ type: "push_permission", state: answer === "denied" ? "denied" : "default" });
      patch({ notifications: answer === "denied" ? "off" : "unasked" });
    }
  } catch { setPush({ failure: "on" }); }
  finally { setPush({ asking: false }); }
}

/** Off is kept across reconnects and removes subscriptions for every paired computer in this browser. */
export async function disableNotifications(): Promise<void> {
  choose(false);
  await stopSubscriptions();
}

/** Reconciliation retries every scope without rewriting a possibly unsaved choice. */
async function stopSubscriptions(): Promise<void> {
  // A new connection still needs this frame while another scope is being cleaned.
  send({ type: "push_permission", state: "denied" });
  patch({ notifications: "off" });
  if (stopping) return stopping;
  setPush({ stopping: true });
  const pending = subscribing;
  const wantsOff = () => !enabled() || permission() === "denied";
  const result = (async () => {
    let failed = false;
    try {
      // The attempt admitted before Off owns any late subscription until its cleanup ends.
      if (pending) await pending;
      const stop = async (worker: ServiceWorkerRegistration | null | undefined) => {
        const subscription = await worker?.pushManager?.getSubscription();
        if (wantsOff()) await unsubscribe(subscription);
      };
      const outcomes = await Promise.allSettled((await hostStore().list()).map(async (host) => {
        const worker = await navigator.serviceWorker.getRegistration(`/push/${host.room}/`);
        if (worker && new URL(worker.scope).pathname === `/push/${host.room}/`) await stop(worker);
      }));
      failed = outcomes.some((outcome) => outcome.status === "rejected");
    } catch { failed = true; }
    if (wantsOff()) setPush({ failure: failed ? "off" : null });
  })();
  stopping = result;
  try { await result; }
  finally { stopping = null; setPush({ stopping: false }); }
}

/** Registration refusal is actionable on the switch; a late success cannot undo Off. */
export function browserPushResult(notifications: "on" | "refused"): void {
  if (notifications === "refused") { if (enabled()) setPush({ failure: "on" }); }
  else if (!enabled()) { patch({ notifications: "off" }); send({ type: "push_permission", state: "denied" }); }
  else setPush({ failure: null });
}

/** After each meta: honor this phone's choice even when a computer has an older global mode. */
export async function syncPush(): Promise<void> {
  const state = usePhone.getState();
  if (state.demo || !pushSupported()) return;
  const current = permission();
  setPush({ permission: current });
  if (!enabled() || current === "denied") {
    await stopSubscriptions();
  } else if (current === "granted") {
    await subscribe();
  }
}

/** A revoked phone keeps no subscription of its own (D-19). */
export async function forgetPush(): Promise<void> {
  if (!serviceWorkerAllowed()) return;
  const host = currentHost();
  if (host) await dropHostPush(host.room);
}

/** Closes the notifications of agents no longer waiting or done, once the list is known (D-21). */
export async function closeStaleNotifications(groups: AgentGroup[], own?: OwnListed, agentsWhole = true): Promise<void> {
  const worker = await registration();
  if (!worker) return;
  try {
    const shown = await worker.getNotifications();
    const stale = new Set(staleTags(shown.map((notification) => notification.tag), groups, own, agentsWhole));
    for (const notification of shown) if (stale.has(notification.tag)) notification.close();
  } catch {
    // getNotifications is missing on some engines; the next push closes them instead.
  }
}
