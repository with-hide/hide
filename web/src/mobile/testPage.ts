// The phone app for its own tests: one import of it for a test file, and a page of it for each test.
//
// Importing the app reads its 600 modules and runs them cold, most of a second on a laptop and several on a Windows runner beside
// other files, so a test never imports it again: `freshPage` starts the page over as opening another computer does (`leaveHost`),
// puts every store back to what its import made, and ends the page before it, a timed-out test's too. Each page pairs with a
// computer of its own (mission-127: every phone pairs with the relay QR on the app's origin), so what the app holds or keeps
// by computer is never the last test's. The session socket is the test's own `WebSocket` stand-in, spoken to in plain JSON: what
// is under test is the app above the session; the session's roads and cipher are relaySocket.test.ts's and hide-relay-protocol's.
//
// A test of what one load of the app leaves for the next, `keptList.test.tsx`, resets the modules instead, as a load does.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { beforeAll, vi } from "vitest";
import type { StateCreator } from "zustand";
import type { PairingQr } from "../../../hide-relay-protocol/web";
import { FIRST_LISTS_PING } from "./keptList";

/**
 * How long a test file's import of the phone app may take: it transforms the app's whole module graph, which on a Windows runner
 * beside the other test files ran past vitest's 10 s default for a hook, in a file that took 18 to 38 s there as a whole. A hang
 * guard for that import, above the slowest whole file seen, not a bound on how fast it should be.
 */
const IMPORT_BUDGET_MS = 60_000;

/** What the page listens to for as long as it is open (`listenToPage`): a page that is over hears none of it. */
const PAGE_EVENTS = new Set(["online", "offline", "visibilitychange", "pagehide", "pageshow", "popstate"]);

/** Starts each store of the app over with what its module makes at import, a kept choice read again. */
const starts: (() => void)[] = [];
let heard: (() => void)[] = [];
let shown: { root: Root; container: HTMLElement }[] = [];
let pages = 0;

/**
 * Every computer answers a `ping`, and the phone counts on it for all it sends (`outgoing.ts`): a socket's stand-in calls this with
 * what it was sent, and keeps what is no such `ping` for its test. The one behind the first lists (`FIRST_LISTS_PING`) is the test's to
 * answer, once it said them.
 */
export function answersPing(socket: { onmessage: ((event: { data: string }) => void) | null }, data: string): boolean {
  const message = JSON.parse(data) as { type: string; id?: number };
  if (message.type !== "ping" || message.id === FIRST_LISTS_PING) return false;
  queueMicrotask(() => socket.onmessage?.({ data: JSON.stringify({ type: "pong", id: message.id }) }));
  return true;
}

/** The computer this test's page pairs with. */
export function pageQr(): PairingQr {
  return { v: 2, name: "Mac", device_key: "d".repeat(43), noise_key: "n".repeat(43), room: String(pages).padStart(43, "r"), code: "c".repeat(22) };
}

/**
 * Imports the app, or the part of it `load` names, once before the file's tests, so its cost is this hook's and never the first
 * test's; `freshPage` then gives each test a page of it. The file mocks what it talks to by itself.
 */
export function importAppFirst(load: () => Promise<unknown> = () => import("./App")): void {
  beforeAll(async () => {
    vi.doMock("zustand", async (original) => {
      const zustand = await original<typeof import("zustand")>();
      const made = <T>(init: StateCreator<T>) => {
        const store = zustand.create<T>(init);
        starts.push(() => store.setState(init(store.setState, store.getState, store), true));
        return store;
      };
      return { ...zustand, create: <T>(init?: StateCreator<T>) => (init ? made(init) : made) };
    });
    // jsdom has none, and a conversation and a sheet watch what they hold.
    globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
    await load();
    for (const target of [window, document]) {
      const add = target.addEventListener.bind(target);
      target.addEventListener = (type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions) => {
        add(type, listener, options);
        if (PAGE_EVENTS.has(type)) heard.push(() => target.removeEventListener(type, listener, options));
      };
    }
  }, IMPORT_BUDGET_MS);
}

/** `importAppFirst` for a page opened from the pairing QR of `pageQr`, whose session socket is the test's `WebSocket`. */
export function importPhoneApp(load?: () => Promise<unknown>): void {
  vi.doMock("./relayRuntime", async (original) => ({
    ...(await original<typeof import("./relayRuntime")>()),
    hostedPhone: () => true,
    takePairing: async () => pageQr(),
  }));
  vi.doMock("./relaySocket", async (original) => ({
    ...(await original<typeof import("./relaySocket")>()),
    // A constructor that returns an object makes `new` give that object: the stand-in is the session socket.
    RelaySocket: class { constructor() { return new WebSocket("wss://relay.test/ws"); } },
  }));
  importAppFirst(load);
}

/** Presses the title of the conversation's page in `page`, and gives the sheet it opens, whose rows a test presses (`TalkHead`). */
export async function openHead(page: ParentNode = document): Promise<HTMLElement> {
  await act(async () => page.querySelector<HTMLElement>("[data-phone-head-press]")!.click());
  return document.querySelector<HTMLElement>('[data-phone-head-sheet][data-state="open"]')!;
}

/** Follows a stand-in for the phone's screen, as the app does (`main.tsx`), so a box entered in the page is under the keyboard until it is left; the stop is returned. The page has to stand in the document. */
export async function phoneScreen(): Promise<() => void> {
  const { followVisualViewport } = await import("./viewport");
  const visualViewport = Object.assign(new EventTarget(), { width: 393, height: 852 }) as unknown as VisualViewport;
  return followVisualViewport({ visualViewport, scrollTo: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined } as unknown as Parameters<typeof followVisualViewport>[0]);
}

/** Opens what stands folded over a conversation's box, as a press on its line does (`useOverBoxFold`). */
export async function openOverBox(container: ParentNode): Promise<void> {
  const line = container.querySelector<HTMLElement>("[data-tray-unfold], [data-phone-queue-fold]");
  if (!line) throw new Error("nothing stands folded over the box");
  await act(async () => line.click());
}

/** What a person reads of `element`: its words but those of a part that is folded away. */
export function readable(element: Element): string {
  const shown = element.cloneNode(true) as Element;
  for (const folded of shown.querySelectorAll("[inert]")) folded.remove();
  return shown.textContent ?? "";
}

/** The screen on view: the ones kept under it stay in the page, hidden (`PageStack.tsx`). */
export const ON_VIEW = '[data-phone-page="top"]';
/** Whether a person sees `element`, as far as the stack of screens goes: it is no kept screen's. */
export const onView = (element: Element): boolean => element.closest(`[data-phone-page]:not(${ON_VIEW})`) === null;

/** Ends the page before this one and starts the next, on a computer of its own, as a load of the app would. */
export async function freshPage(): Promise<void> {
  const connection = await import("./connection");
  for (const { root, container } of shown) {
    await act(async () => root.unmount());
    container.remove();
  }
  shown = [];
  for (const forget of heard) forget();
  heard = [];
  const address = location.href;
  connection.leaveHost("all");
  (await import("./botThreads")).forgetUnanswered();
  for (const start of starts) start();
  // The page that ended followed its bot into the address (`followBotAddress`); the next one opens what its test's address names.
  if (location.href !== address) history.replaceState(null, "", address);
  pages += 1;
}

/** A React root in `container` that ends with this test's page. */
export function pageRoot(container: HTMLElement): Root {
  const root = createRoot(container);
  shown.push({ root, container });
  return root;
}

/** Opens the pairing page on `connection`: `pageQr`'s computer, before Connect. */
export async function openPairing(connection: typeof import("./connection")): Promise<void> {
  connection.start();
  await vi.waitFor(() => {
    if (!connection.currentHost()) throw new Error("the pairing page has not opened");
  });
}

/** Opens the pairing page of `connection` and presses Connect. */
export async function pairOn(connection: typeof import("./connection")): Promise<void> {
  await openPairing(connection);
  connection.pairNow();
}
