// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { configureAccessCalls, receiveAccessResult, type AccessCall } from "../accessCall";
import { createActions } from "../actions";
import { clientI18n } from "../i18n/translator";
import { NOTHING_UNDER_WAY } from "../pairing";
import type { AccessConnection, AccessSection, DeskBot } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import type { DispatchFn } from "../ws";
import { ExternalToolsTab } from "./ExternalToolsTab";

// Settings › 외부 연결 (PRD external-connections B20, B23, B24, B26, B27, B30, B38; final3.html ⑤), drawn from the
// core's `access` section and answered with `access_*` events and `access_call`s, as a press in the window sends them.

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

// A whole minute, so the shared clock read to the minute is this moment.
const NOW = Date.UTC(2026, 10, 14, 8, 0, 0);
const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
const savedLanguage = clientI18n.language;

afterEach(async () => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  await clientI18n.changeLanguage(savedLanguage);
  configureAccessCalls(null);
  vi.unstubAllGlobals();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

function link(over: Partial<AccessConnection>): AccessConnection {
  return {
    id: "conn-1", name: "nightly-cron", mode: { kind: "full" }, program: "/usr/local/bin/nightly", created_ms: NOW - 86_400_000,
    last_used_ms: NOW - 3 * 60_000, post_count: 0, agent_count: 0, mission_count: 0, ...over,
  };
}

function section(over: Partial<AccessSection>): AccessSection {
  return { machine: "local", limit: 16, pending: [], invites: [], connections: [], ...over };
}

const bot = (id: string, name: string): DeskBot => ({
  id, name, default: false, look: { animal: "cat", color: "teal" }, look_picked: false, photo: null, agent: "claude", model: null, effort: null,
  selection: { agent: "claude", model: null, effort: null }, project: null, words: "", memory: false, memory_problem: null, threads: 1, running: 0,
});

/** A Hide Bot section with bot `b1` (강의준비), on or off. */
const desk = (enabled: boolean) => ({ settings: { enabled }, bots: [bot("b1", "강의준비")], lane: {} });

async function mount(access: AccessSection | null, language: "en" | "ko" = "ko", extra: Record<string, unknown> = {}) {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  await clientI18n.changeLanguage(language);
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => {
    useShellStore.setState({ connection: "live", access, pairing: NOTHING_UNDER_WAY, desk: desk(true), ...extra } as never);
    useUiStore.getState().openSettings("externalTools");
    root.render(<ExternalToolsTab actions={actions} />);
  });
  const q = (selector: string) => container.querySelector(selector) as HTMLElement | null;
  const press = async (selector: string) => { await act(async () => { (document.querySelector(selector) as HTMLElement).click(); }); };
  return { events, q, press, container, unmount: () => act(async () => root.unmount()) };
}

const sent = (events: Parameters<DispatchFn>[0][]) => events.map((event) => [event.kind, event.payload]);

it("puts each request up with what it asks for in the warning words, and only approves or refuses it (B20)", async () => {
  const { events, q, press, unmount } = await mount(section({
    pending: [
      { id: "req-1", name: "Hermes", mode: { kind: "bot", bot: "b1" }, program: "/opt/hermes/bin/hermes", requested_ms: NOW },
      { id: "req-2", name: "orca", mode: { kind: "full" }, program: "/bin/orca", requested_ms: NOW },
    ],
  }));
  expect(q('[data-access-pending-line="req-1"]')?.textContent).toContain("강의준비 봇과 대화하려고 해요. 봇은 Hide에서 모든 일을 할 수 있어요");
  expect(q('[data-access-pending-line="req-2"]')?.textContent).toContain("나처럼 모든 명령을 쓰려고 해요");
  expect(q('[data-access-pending="req-2"] [data-access-mode-pill="full"]')?.textContent).toBe("전체 연결");
  // Two buttons a row and nothing to choose.
  expect(q('[data-access-pending="req-1"]')!.querySelectorAll("button")).toHaveLength(2);
  await press('[data-access-approve="req-1"]');
  await press('[data-access-refuse="req-2"]');
  expect(sent(events)).toEqual([["access_approve", { id: "req-1" }], ["access_refuse", { id: "req-2" }]]);
  await unmount();
});

it("says a request changed when the one approved was replaced or gone, and makes nothing from the old one (B23)", async () => {
  const asked = { id: "req-1", name: "Hermes", mode: { kind: "full" as const }, program: "/bin/hermes", requested_ms: NOW };
  const { q, press, unmount } = await mount(section({ pending: [asked] }));
  await press('[data-access-approve="req-1"]');
  // The tool cancelled and asked again under the same name: the new request says the old one changed.
  await act(async () => useShellStore.setState({ access: section({ pending: [{ ...asked, id: "req-2", mode: { kind: "bot", bot: "b1" } }] }) }));
  expect(q('[data-access-request-changed="req-2"]')?.textContent).toBe("요청이 바뀌었어요");
  await press('[data-access-approve="req-2"]');
  // This one was gone before the approval reached the core, which made nothing.
  await act(async () => useShellStore.setState({ access: section({}) }));
  expect(q('[data-access-request-changed="gone"]')?.textContent).toBe("요청이 바뀌었어요");
  await unmount();
});

it("lists full connections with their work and last use, warns that started work stays, and disconnects at once (B26, B27)", async () => {
  const { events, q, press, unmount } = await mount(section({
    connections: [
      link({ id: "c1", name: "orca", agent_count: 2, mission_count: 1 }),
      link({ id: "c2", name: "nightly", last_used_ms: NOW - 60_000 }),
      link({ id: "c3", name: "Hermes", mode: { kind: "bot", bot: "b1" }, post_count: 12 }),
    ],
  }));
  expect(q('[data-access-connections="full"]')?.getAttribute("data-access-connection-count")).toBe("2");
  expect(q('[data-access-line="c1"]')?.textContent).toBe("에이전트 2 · 미션 1 · 3분 전 사용");
  expect(q('[data-access-warning="c1"]')?.textContent).toBe("끊어도 이 연결이 띄운 일은 내 것으로 남아요");
  expect(q('[data-access-warning="c2"]')).toBeNull();
  // A bot connection reads `Hermes → 강의준비` with the bot's face, its posts and last use, under 봇 연결.
  const row = q('[data-access-connection="c3"]')!;
  expect(row.closest('[data-access-connections="bot"]')).not.toBeNull();
  expect(row.querySelector("[data-bot-face]")).not.toBeNull();
  expect(row.textContent).toContain("→");
  expect(row.textContent).toContain("강의준비");
  expect(q('[data-access-line="c3"]')?.textContent).toBe("글 12개 · 3분 전");
  expect(q('[data-access-revoke="c1"]')?.getAttribute("aria-label")).toBe("orca 끊기");
  await press('[data-access-revoke="c1"]');
  await press('[data-access-revoke="c3"]');
  expect(sent(events)).toEqual([["access_revoke", { id: "c1" }], ["access_revoke", { id: "c3" }]]);
  await unmount();
});

it("opens a bot connection's bot overview from its row, and says bot connections wait for Hide Bot while it is off (B26, B30)", async () => {
  const connections = [link({ id: "c3", name: "Hermes", mode: { kind: "bot", bot: "b1" } })];
  const { q, press, unmount } = await mount(section({ connections }));
  expect(q("[data-access-bot-off]")).toBeNull();
  await press('[data-access-bot-overview="c3"]');
  // Settings closes on the bot's room.
  expect(useUiStore.getState().overlay).not.toBe("settings");
  expect(useUiStore.getState().deskRoom.bot).toBe("b1");
  await act(async () => useShellStore.setState({ desk: desk(false) } as never));
  expect(q("[data-access-bot-off]")?.textContent).toContain("봇 연결은 Hide Bot을 켜야 써요");
  // The overview waits for Hide Bot; Disconnect stays.
  expect(q('[data-access-bot-overview="c3"]')).toBeNull();
  expect(q('[data-access-revoke="c3"]')).not.toBeNull();
  await press("[data-access-bot-settings]");
  expect(useUiStore.getState().settingsTab).toBe("bots");
  await unmount();
});

it("draws each empty list as one line, and the requests only while one waits", async () => {
  const { q, unmount } = await mount(section({}));
  expect(q('[data-access-empty="full"]')?.textContent).toBe("전체 연결이 없어요");
  expect(q('[data-access-empty="bot"]')?.textContent).toBe("봇 연결이 없어요. 봇 개요에서 연결해요");
  expect(q("[data-access-pending-count]")).toBeNull();
  await unmount();
});

/** Answers the window's `access_call`s as the core would, with `answer`, and records each call. */
function answering(answer: (call: AccessCall) => { ok: true; value: unknown } | { ok: false; code: string }) {
  const calls: AccessCall[] = [];
  configureAccessCalls((event) => {
    const { request_id, call } = event.payload as { request_id: string; call: AccessCall };
    calls.push(call);
    queueMicrotask(() => receiveAccessResult({ request_id, ...answer(call) }));
    return true;
  });
  return calls;
}

const MADE = { id: "inv-1", name: "orca", mode: { kind: "full" }, code: "K7Q4-MZ2P-X3RD", expires_ms: NOW + 10 * 60_000 };
const settle = () => act(async () => { await Promise.resolve(); await Promise.resolve(); });

it("makes a full connection in its short dialog, says a refusal under the name, then shows the sentence with the code (B2-B4, B24)", async () => {
  const calls = answering((call) => (call.call === "invite" && call.name === "taken" ? { ok: false, code: "access_name_taken" } : { ok: true, value: MADE }));
  const { press, unmount } = await mount(section({}));
  await press('[data-access-create="full"]');
  expect(document.querySelector('[data-access-create-line="full"]')?.textContent).toBe("밖의 프로그램이 나처럼 Hide의 모든 명령을 써요.");
  expect(document.querySelector('[data-access-create-warning="full"]')?.textContent).toBe("이 프로그램은 나와 같은 권한을 가져요. 기기 추가·삭제만 못 해요.");
  expect(document.querySelector('[data-access-picture="full"]')?.getAttribute("aria-label")).toBe("Hide 밖의 프로그램이 명령하면 Hide의 에이전트, 미션, 패인에서 바로 실행돼요");
  const name = document.querySelector<HTMLInputElement>("[data-access-create-name]")!;
  const type = async (text: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(name, text);
    name.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const submit = () => document.querySelector<HTMLButtonElement>("[data-access-create-submit]")!;
  await type("a b");
  expect(submit().disabled).toBe(true);
  await type("taken");
  await act(async () => submit().click());
  await settle();
  expect(document.querySelector("[data-access-create-refusal]")?.textContent).toBe("같은 이름의 연결이 이미 있어요");
  await type("orca");
  await act(async () => submit().click());
  await settle();
  expect(calls).toEqual([{ call: "invite", name: "taken", mode: { kind: "full" } }, { call: "invite", name: "orca", mode: { kind: "full" } }]);
  expect(document.querySelector("[data-access-create-dialog]")).toBeNull();
  const sentence = document.querySelector("[data-access-sentence-text]")?.textContent ?? "";
  expect(sentence).toContain("`hide bot join K7Q4-MZ2P-X3RD` 명령을 실행하고");
  expect(sentence).toContain("`hide guide bots`를 읽고");
  await unmount();
});

it("lists a code that waits for its AI with its time left, copies the live code's sentence, and gives a new code once it ran out (B3, B24)", async () => {
  const calls = answering((call) => ({ ok: true, value: { ...MADE, id: "id" in call ? call.id : MADE.id } }));
  const copied: string[] = [];
  vi.stubGlobal("navigator", { clipboard: { writeText: async (text: string) => { copied.push(text); } } });
  const { events, q, press, unmount } = await mount(section({
    invites: [
      { id: "live", name: "orca", mode: { kind: "full" }, created_ms: NOW - 60_000, expires_ms: NOW + 9 * 60_000 },
      { id: "ended", name: "nightly", mode: { kind: "full" }, created_ms: NOW - 11 * 60_000, expires_ms: NOW - 60_000 },
    ],
  }));
  expect(q('[data-access-invite-line="live"]')?.textContent).toContain("연결 기다리는 중");
  expect(q('[data-access-invite="ended"]')?.getAttribute("data-access-invite-expired")).toBe("true");
  expect(q('[data-access-invite-copy="ended"]')).toBeNull();
  await press('[data-access-invite-renew="ended"]');
  await settle();
  expect(calls).toContainEqual({ call: "renew", id: "ended" });
  expect(document.querySelector('[data-access-sentence="ended"]')).not.toBeNull();
  await press('[data-access-invite-cancel="live"]');
  expect(sent(events)).toContainEqual(["access_invite_cancel", { id: "live" }]);
  await unmount();
});

it("lets only this machine's own window answer, make, copy or disconnect, and lists the same names elsewhere (B38)", async () => {
  const { q, unmount } = await mount(section({
    pending: [{ id: "req-1", name: "Hermes", mode: { kind: "full" }, program: "/bin/hermes", requested_ms: NOW }],
    invites: [{ id: "live", name: "orca", mode: { kind: "full" }, created_ms: NOW, expires_ms: NOW + 600_000 }],
    connections: [link({ id: "c1", name: "nightly" })],
  }), "ko", { pairing: null });
  expect(q('[data-access-connection="c1"]')?.textContent).toContain("nightly");
  for (const selector of ["[data-access-pending-count]", '[data-access-create="full"]', '[data-access-invite="live"]', '[data-access-revoke="c1"]']) {
    expect(q(selector), selector).toBeNull();
  }
  await unmount();
});

it("waits for the core's section before drawing either list", async () => {
  const { q, container, unmount } = await mount(null);
  expect(container.textContent).toContain("hide에 연결 중…");
  expect(q("[data-access-connections]")).toBeNull();
  await unmount();
});
