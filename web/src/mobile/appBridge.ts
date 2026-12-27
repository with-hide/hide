/**
 * The web app's side of the apps' plugins (`mobile/ios/App/HideShell`, `mobile/android/app`), which have the same names
 * and call shapes on both. Capacitor injects `window.Capacitor` into the app's main frame, so nothing is bundled here and
 * the hosted site carries no part of it; a page that is not the app has no bridge and these are never called
 * (`appHost()`). The native side answers only a call from that main frame, and only for the plugins its gate names
 * (`BridgeGate.appPlugins` on iOS, `BridgeGate.APP_PLUGINS` on Android); an app bundle without `HidePush` is asked nothing
 * about notifications (`appPushAvailable()`).
 */
import { SHEET_PULLED } from "../components/ui/sheet-pull";
import type { Hears } from "../voice/onDevice";
import { appHost } from "./appHost";

interface Bridge {
  nativePromise(plugin: string, method: string, options?: Record<string, unknown>): Promise<unknown>;
  addListener(plugin: string, event: string, callback: (data: unknown) => void): { remove: () => void };
}

function bridge(): Bridge {
  const found = (window as unknown as { Capacitor?: Bridge }).Capacitor;
  if (!appHost() || !found || typeof found.nativePromise !== "function") throw new Error("app_bridge_missing");
  return found;
}

/** The word the native side rejects with (`keychain_failed`, `camera_denied`, `cancelled`, ...), or `unknown`. */
export function nativeCode(error: unknown): string {
  const code = (error as { code?: unknown } | null)?.code;
  return typeof code === "string" ? code : "unknown";
}

export interface KeychainItem { noiseKey: string; credential: string | null }

/** One Keychain item per computer, found by its room; there is no call by any other key. */
export const keychain = {
  async save(room: string, item: KeychainItem): Promise<void> {
    await bridge().nativePromise("HideKeychain", "save", { room, noiseKey: item.noiseKey, ...(item.credential ? { credential: item.credential } : {}) });
  },
  async read(room: string): Promise<KeychainItem | null> {
    const answer = await bridge().nativePromise("HideKeychain", "read", { room }) as { found?: boolean; noiseKey?: string; credential?: string };
    if (!answer.found || typeof answer.noiseKey !== "string") return null;
    return { noiseKey: answer.noiseKey, credential: typeof answer.credential === "string" ? answer.credential : null };
  },
  async remove(room: string): Promise<void> {
    await bridge().nativePromise("HideKeychain", "remove", { room });
  },
  async list(): Promise<string[]> {
    const answer = await bridge().nativePromise("HideKeychain", "list") as { rooms?: unknown };
    if (!Array.isArray(answer.rooms) || !answer.rooms.every((room) => typeof room === "string")) throw new Error("keychain_list_invalid");
    return answer.rooms as string[];
  },
};

/** The words the native scanner draws (`ScannerText`): it owns no catalog, so the page sends them in its language. */
export interface ScannerWords { title: string; hint: string; whereTitle: string; whereBody: string; deniedTitle: string; deniedBody: string; openSettings: string; close: string }

/** The camera scanner: the text of one Hide pairing link, or a rejection with `cancelled`, `busy` or `invalid_text`, or, for a code that is not a pairing link, only why: `not_hide_qr` or `old_hide_qr` (an older Hide's Tailscale QR). The camera permission is asked here, on the person's tap, and a camera that is refused or unusable is the scanner's own guidance screen, closed by the person. */
export async function scanQr(text: ScannerWords): Promise<string> {
  const answer = await bridge().nativePromise("HideScanner", "scan", { text: { ...text } }) as { value?: unknown };
  if (typeof answer.value !== "string") throw new Error("scan_invalid");
  return answer.value;
}

export async function appInfo(): Promise<{ version: string; build: string }> {
  const answer = await bridge().nativePromise("HideApp", "info") as { version?: unknown; build?: unknown };
  return { version: typeof answer.version === "string" ? answer.version : "", build: typeof answer.build === "string" ? answer.build : "" };
}

/** The pairing link that opened the app, once; null when none waits. Native has checked its shape only. */
export async function takeLink(): Promise<string | null> {
  const answer = await bridge().nativePromise("HideApp", "takeLink") as { link?: unknown };
  return typeof answer.link === "string" ? answer.link : null;
}

/** Whether this app's `HideApp` answers `method`, asked before each call: an app built before it does not list it in what Capacitor says of its plugins, and its gate would leave the call unanswered. */
function appTakes(method: string): boolean {
  const headers = (window as unknown as { Capacitor?: { PluginHeaders?: { name?: unknown; methods?: { name?: unknown }[] }[] } }).Capacitor?.PluginHeaders;
  return appHost() && Array.isArray(headers) && headers.some((plugin) => plugin.name === "HideApp" && Array.isArray(plugin.methods) && plugin.methods.some((one) => one.name === method));
}

export const canOpenWeb = (): boolean => appTakes("openWeb");

/**
 * One light tap of the phone's own under the finger, for the four things that go out or give way for good: words sent, an approval or
 * an answer, a merge, and a sheet pulled closed (operator decision 2026-12-24). Nothing in a browser or in an app built before it.
 */
export function tapFelt(): void {
  if (!appTakes("tapFelt")) return;
  void bridge().nativePromise("HideApp", "tapFelt").catch((error: unknown) => console.warn("phone.tap_unfelt", nativeCode(error)));
}

/** Taps as a finger's pull closes a sheet, on the app's screens and the start pages alike. */
export function followPulledSheets(): void {
  document.addEventListener(SHEET_PULLED, tapFelt);
}

/**
 * What goes up or down with the keyboard: all from `from` down, passing under what stands above `under`, in the page's pixels from its
 * top; or a sheet, which stands on the web view's foot (`"sheet"`).
 */
export type Riding = { under: number; from: number } | "sheet";

/** Tells the iPhone's app what goes with its keyboard, should that come or go now; the app carries it, as the page is not drawn anew in time. */
export function tellRiding(riding: Riding | null): void {
  if (!appTakes("ride")) return;
  const said = riding === "sheet" ? { sheet: true } : { ...riding };
  void bridge().nativePromise("HideApp", "ride", said).catch((error: unknown) => console.warn("phone.ride_untold", nativeCode(error)));
}

/** Whether the app asks to be told if there is anything to go back from (`tellBack`): the Android app, whose system back leaves it otherwise. */
export const canTellBack = (): boolean => appTakes("back");

export async function tellBack(can: boolean): Promise<void> {
  await bridge().nativePromise("HideApp", "back", { can });
}

/** Opens a page of the internet over the app; answers once it is up. Rejects `refused_address`, `busy` or `unavailable`. */
export async function openWeb(url: string): Promise<void> {
  await bridge().nativePromise("HideApp", "openWeb", { url });
}

/** Called when a link waits; the event carries no link, `takeLink` does. Returns the way to stop listening. */
export function onLink(callback: () => void): () => void {
  const handle = bridge().addListener("HideApp", "link", callback);
  return () => handle.remove();
}

/** The light or dark the page shows, so the status bar, the keyboard and the system's colors follow it. */
export async function setAppearance(scheme: "light" | "dark" | "system"): Promise<void> {
  await bridge().nativePromise("HideApp", "appearance", { scheme });
}

/**
 * What the computer needs to encrypt a notice for this phone; the private half never leaves the app's key store
 * (`HidePush`). The iOS app answers Apple's token and its environment; the Android app answers `service: "fcm"` and
 * Google's token, with no environment.
 */
export type PushRegistration =
  | { service: "apns"; token: string; environment: "sandbox" | "production"; p256dh: string; auth: string }
  | { service: "fcm"; token: string; p256dh: string; auth: string };
export type PushPermission = "unknown" | "granted" | "denied";

function registrationOf(answer: { found?: boolean; service?: unknown; token?: unknown; environment?: unknown; p256dh?: unknown; auth?: unknown }): PushRegistration | null {
  if (!answer.found) return null;
  const { service, token, environment, p256dh, auth } = answer;
  if (typeof token !== "string" || typeof p256dh !== "string" || typeof auth !== "string") throw new Error("push_registration_invalid");
  if (service === "fcm") return { service, token, p256dh, auth };
  if (service !== undefined || (environment !== "sandbox" && environment !== "production")) throw new Error("push_registration_invalid");
  return { service: "apns", token, environment, p256dh, auth };
}

/** The app's notifications: allowed or not, one computer's key and registration, and the agent a tap named. There is no call that reads a private key or sends an action. */
export const push = {
  async state(): Promise<PushPermission> {
    const answer = await bridge().nativePromise("HidePush", "state") as { permission?: unknown };
    return answer.permission === "granted" || answer.permission === "denied" ? answer.permission : "unknown";
  },
  /** Asks the system for permission (only now, from the person's tap), registers with Apple and makes the computer's key. Rejects `denied`, `token_timeout`, `token_unavailable` or `keychain_failed`. */
  async enable(room: string): Promise<PushRegistration> {
    const registration = registrationOf(await bridge().nativePromise("HidePush", "enable", { room }) as never);
    if (!registration) throw new Error("push_registration_missing");
    return registration;
  },
  /** The registration to send again, or null when the system no longer allows notifications or this computer has no key. */
  async registration(room: string): Promise<PushRegistration | null> {
    return registrationOf(await bridge().nativePromise("HidePush", "registration", { room }) as never);
  },
  /** Deletes a computer's key: its notices open no more. */
  async forget(room: string): Promise<void> {
    await bridge().nativePromise("HidePush", "forget", { room });
  },
  /** The agent a tapped notification named, once. */
  async takeOpen(): Promise<{ room: string; deviceId: string; paneId: string } | null> {
    const answer = await bridge().nativePromise("HidePush", "takeOpen") as { room?: unknown; device_id?: unknown; pane_id?: unknown };
    return typeof answer.room === "string" && typeof answer.device_id === "string" && typeof answer.pane_id === "string"
      ? { room: answer.room, deviceId: answer.device_id, paneId: answer.pane_id } : null;
  },
  /** The demo's sample notification: a local one, with no token, key or network, worded by the app from a real notice's fields. */
  async demoSample(words: { title: string; status_code: string; state: string; detail: string; place: string }): Promise<void> {
    await bridge().nativePromise("HidePush", "demoSample", { words });
  },
  /** iOS Settings for this app, where a refused permission is turned on again. */
  async openSettings(): Promise<void> {
    await bridge().nativePromise("HidePush", "openSettings");
  },
  /** The computers whose notices this phone opens, and the notifications it shows of them, each with its computer and line. */
  async notices(): Promise<ShownNotices> {
    const answer = await bridge().nativePromise("HidePush", "notices") as { rooms?: unknown; delivered?: unknown };
    const rooms = Array.isArray(answer.rooms) ? answer.rooms.filter((room): room is string => typeof room === "string") : [];
    const delivered = Array.isArray(answer.delivered)
      ? answer.delivered.flatMap((one: { room?: unknown; tag?: unknown }) => typeof one?.room === "string" && typeof one.tag === "string" ? [{ room: one.room, tag: one.tag }] : [])
      : [];
    return { rooms, delivered };
  },
  /**
   * One computer's list has arrived: its notifications whose lines left its 내 차례 (`close`) close, never another computer's, and
   * its 내 차례 count joins the icon number (iOS; Android has no number of its own to set).
   */
  async settle(room: string, close: readonly string[], count: number | null): Promise<void> {
    // No count where the page could not count 내 차례: the icon keeps the number it had.
    await bridge().nativePromise("HidePush", "settle", { room, close: [...close], ...(count === null ? {} : { count }) });
  },
};

/** What the app shows of the computers whose notices it opens (`push.notices`). */
export type ShownNotices = { rooms: string[]; delivered: { room: string; tag: string }[] };

/** Called when a tap named an agent; the event carries no target, `takeOpen` does. Returns the way to stop listening. */
export function onPushOpen(callback: () => void): () => void {
  const handle = bridge().addListener("HidePush", "open", callback);
  return () => handle.remove();
}

/** Why the phone's recognizer did not start, or ended by itself: the codes `HideSpeech` rejects and ends with. */
/** `left_device`: the phone's own recognizer failed before a first word, and the next session goes to the system's service. */
export type SpeechRefusal = "microphone_denied" | "recognition_denied" | "unavailable" | "offline" | "left_device" | "microphone_missing" | "busy" | "cancelled" | "background" | "interrupted" | "failed";

const SPEECH_REFUSALS: ReadonlySet<string> = new Set<SpeechRefusal>(["microphone_denied", "recognition_denied", "unavailable", "offline", "left_device", "microphone_missing", "busy", "cancelled", "background", "interrupted", "failed"]);

/** A code from `HideSpeech` as one the page words, `failed` for any other. */
export function speechRefusal(code: string): SpeechRefusal {
  return SPEECH_REFUSALS.has(code) ? (code as SpeechRefusal) : "failed";
}

/** What `HideSpeech` tells while a session listens. */
export type SpeechEvent =
  | { kind: "heard"; session: string; text: string }
  | { kind: "level"; session: string; level: number }
  | { kind: "sound"; session: string; bytes: Uint8Array; last: boolean }
  | { kind: "wordless"; session: string; reason: SpeechRefusal }
  | { kind: "ended"; session: string; reason: SpeechRefusal; text: string };

const text = (value: unknown) => (typeof value === "string" ? value : "");

/**
 * The phone's own speech recognition and voice (`HideSpeech`, docs/ui-behavior/voice-input.md, On the phone): the page gets
 * words, and the microphone's sound (`sound`) only while the computer hears too, for `computerVoice.ts` to send it there. The
 * microphone and recognition are asked on the first `start`, from a person's press.
 */
export const speech = {
  /** Whether one microphone feeds the phone's recognizer for `language` and the computer at once. */
  async both(language: string): Promise<boolean> {
    const answer = await bridge().nativePromise("HideSpeech", "abilities", { language }) as { both?: unknown };
    return answer.both === true;
  },
  /** Listens for session `session` in `language` (`ko-KR`); `talk` turns the input's echo cancellation on. Rejects with a `SpeechRefusal`. */
  async start(session: string, language: string, talk: boolean, hears: Hears): Promise<{ onDevice: boolean }> {
    const answer = await bridge().nativePromise("HideSpeech", "start", { session, language, talk, hears }) as { onDevice?: unknown };
    return { onDevice: answer.onDevice === true };
  },
  /** Ends the listening; answers the session's last words once the recognizer wrote them. */
  async stop(session: string): Promise<string> {
    const answer = await bridge().nativePromise("HideSpeech", "stop", { session }) as { text?: unknown };
    return text(answer.text);
  },
  async cancel(session: string): Promise<void> {
    await bridge().nativePromise("HideSpeech", "cancel", { session });
  },
  /** Reads `words` aloud in `language`; answers how it ended, rejecting when the voice failed. */
  async speak(words: string, language: string): Promise<"done" | "stopped"> {
    const answer = await bridge().nativePromise("HideSpeech", "speak", { text: words, language }) as { end?: unknown };
    return answer.end === "stopped" ? "stopped" : "done";
  },
  async stopSpeaking(): Promise<void> {
    await bridge().nativePromise("HideSpeech", "stopSpeaking");
  },
  /** The languages the phone has a voice for. */
  async voices(): Promise<string[]> {
    const answer = await bridge().nativePromise("HideSpeech", "voices") as { languages?: unknown };
    return Array.isArray(answer.languages) ? answer.languages.filter((one): one is string => typeof one === "string") : [];
  },
  /** Every event of every session; the controller keeps those of its own. Returns the way to stop listening. */
  listen(callback: (event: SpeechEvent) => void): () => void {
    const handles = [
      bridge().addListener("HideSpeech", "heard", (data) => {
        const { session, text: said } = (data ?? {}) as { session?: unknown; text?: unknown };
        if (typeof session === "string") callback({ kind: "heard", session, text: text(said) });
      }),
      bridge().addListener("HideSpeech", "level", (data) => {
        const { session, level } = (data ?? {}) as { session?: unknown; level?: unknown };
        if (typeof session === "string" && typeof level === "number") callback({ kind: "level", session, level });
      }),
      bridge().addListener("HideSpeech", "sound", (data) => {
        const { session, data: sound, last } = (data ?? {}) as { session?: unknown; data?: unknown; last?: unknown };
        if (typeof session === "string") callback({ kind: "sound", session, bytes: Uint8Array.from(atob(text(sound)), (one) => one.charCodeAt(0)), last: last === true });
      }),
      bridge().addListener("HideSpeech", "wordless", (data) => {
        const { session, reason } = (data ?? {}) as { session?: unknown; reason?: unknown };
        if (typeof session === "string") callback({ kind: "wordless", session, reason: speechRefusal(text(reason)) });
      }),
      bridge().addListener("HideSpeech", "ended", (data) => {
        const { session, reason, text: said } = (data ?? {}) as { session?: unknown; reason?: unknown; text?: unknown };
        if (typeof session === "string") callback({ kind: "ended", session, reason: speechRefusal(text(reason)), text: text(said) });
      }),
    ];
    return () => handles.forEach((handle) => handle.remove());
  },
};
