// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { noticeWords, openOwnLine, ownNoticeTarget } from "../agentNotices";
import { translate } from "../i18n/client";
import { clientI18n } from "../i18n/translator";
import { NOTHING_UNDER_WAY } from "../pairing";
import type { AccessPending } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import type { DispatchFn } from "../ws";
import { ConnectionRequestToasts } from "./connection-request-toasts";
import { SidebarConnectionRow } from "./sidebar-connection-row";
import { TooltipProvider } from "./ui/tooltip";

// A connection request's 내 차례 row and its arrival notice (PRD external-connections B21-B23), drawn from the core's
// `connection_requests` list and `access` section and answered with the events a press sends.

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

const NONE: never[] = [];
let unmount = () => {};
const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
const savedLanguage = clientI18n.language;

afterEach(async () => {
  await act(async () => { unmount(); });
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  await clientI18n.changeLanguage(savedLanguage);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

type Waiting = { id: string; line: string; name: string; bot?: string };
const first: Waiting = { id: "r1", line: "r1", name: "claude-code", bot: "강의준비" };
/** The same name asked again: a new request id on the same line. */
const replaced: Waiting = { id: "r2", line: "r1", name: "claude-code" };

function snapshot(waiting: Waiting[]) {
  const access = { machine: "local", limit: 16, invites: [], connections: [], pending: waiting.map((request): AccessPending => ({ id: request.id, name: request.name, mode: { kind: "full" }, program: null, requested_ms: 1 })) };
  const scope = { connection_requests: waiting.map((request) => ({ ...request, since_unix_ms: 1 })) };
  return { access, rest: { navigator: { focused_device_id: "local", devices: [{ id: "local", label: "This Mac", kind: "local", state: "local", agent_scope: scope }] } }, pairing: NOTHING_UNDER_WAY };
}

async function mount(waiting: Waiting[]) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  await clientI18n.changeLanguage("ko");
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  unmount = () => root.unmount();
  const send = async (next: Waiting[]) => { await act(async () => { useShellStore.setState(snapshot(next) as never); }); };
  function Screen() {
    const requests = useShellStore((s) => s.rest?.navigator?.devices?.[0]?.agent_scope.connection_requests ?? NONE);
    return (
      <TooltipProvider>
        <ul>{requests.map((request) => <SidebarConnectionRow key={request.id} ask={{ ...request, device_id: "local" }} inset="" actions={actions} />)}</ul>
        <ConnectionRequestToasts actions={actions} />
      </TooltipProvider>
    );
  }
  await send(waiting);
  await act(async () => { root.render(<Screen />); });
  const q = (selector: string) => document.querySelector<HTMLElement>(selector);
  const press = async (selector: string) => { await act(async () => { q(selector)!.click(); }); };
  const menu = async () => {
    await act(async () => { q("[data-connection-ask]")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    return [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  };
  const changed = () => useUiStore.getState().notices.filter((notice) => notice.key === "connection_request_changed").map((notice) => notice.text);
  return { events, actions, send, q, press, menu, changed };
}

const sent = (events: Parameters<DispatchFn>[0][]) => events.map((event) => [event.kind, event.payload]);

it("names who asks and for what, opens Settings › 외부 연결 on a press, and offers only 거절", async () => {
  const page = await mount([first]);
  expect(page.q("[data-connection-ask]")!.textContent).toContain("claude-code 연결 요청");
  expect(page.q("[data-connection-ask-line]")!.textContent).toBe("강의준비 봇과 대화하려고 해요");
  await page.press("[data-connection-ask-open]");
  expect([useUiStore.getState().overlay, useUiStore.getState().settingsTab]).toEqual(["settings", "externalTools"]);
  const items = await page.menu();
  expect(items.map((item) => item.textContent)).toEqual(["거절"]);
  await act(async () => { items[0]!.click(); });
  expect(sent(page.events)).toEqual([["access_refuse", { id: "r1" }]]);
});

it("announces a request that arrives once, and not again when a newer one of its name replaces it", async () => {
  const page = await mount([]);
  await page.send([first]);
  expect(page.q("[data-connection-notice]")!.textContent).toContain("claude-code에서 연결을 요청했어요");
  expect(page.q("[data-connection-notice]")!.textContent).toContain("강의준비 봇과 대화하려고 해요");
  await page.press('[data-connection-notice] button[aria-label]');
  expect(page.q("[data-connection-notice]")).toBeNull();
  await page.send([replaced]);
  expect(page.q("[data-connection-notice]")).toBeNull();
  expect(page.q("[data-connection-ask-line]")!.textContent).toBe("나처럼 모든 명령을 쓰려고 해요");
});

it("takes its notice down with the request, and says nothing of one already waiting when the window opened", async () => {
  const page = await mount([{ id: "old", line: "old", name: "cron" }]);
  expect(page.q("[data-connection-notice]")).toBeNull();
  await page.send([{ id: "old", line: "old", name: "cron" }, first]);
  expect(page.q('[data-connection-notice="r1"]')).not.toBeNull();
  await page.send([{ id: "old", line: "old", name: "cron" }]);
  expect(page.q("[data-connection-notice]")).toBeNull();
});

it("says the request changed when a refusal or a notification press finds it replaced", async () => {
  const page = await mount([first]);
  const items = await page.menu();
  await act(async () => { items[0]!.click(); });
  expect(page.changed()).toEqual([]);
  // The core held a newer request before the refusal reached it.
  await page.send([replaced]);
  expect(page.changed()).toEqual(["요청이 바뀌었어요"]);
  await act(async () => { useUiStore.getState().dismissNotices(); });
  const line = ownNoticeTarget("hide:connection|r1")!;
  await act(async () => { openOwnLine({ ...page.actions, showScreen: (_screen, then) => then?.() }, line); });
  expect(page.changed()).toEqual(["요청이 바뀌었어요"]);
  expect(useUiStore.getState().settingsTab).toBe("externalTools");
});

it("words the operating system's notice as the corner's, and offers no 거절 in another machine's window", async () => {
  const page = await mount([first]);
  await act(async () => { useShellStore.setState({ pairing: null } as never); });
  expect(page.q("[data-connection-ask-more]")).toBeNull();
  expect(await page.menu()).toEqual([]);
  const notice = { tag: "hide:connection|r1", device_id: "local", pane_id: "", kind: "connection", state: "needs_you", title: "claude-code", detail: "강의준비", place: "" } as const;
  expect(noticeWords(translate, notice)).toEqual({ title: "claude-code에서 연결을 요청했어요", body: "강의준비 봇과 대화하려고 해요" });
});
