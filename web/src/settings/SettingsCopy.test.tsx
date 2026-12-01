// @vitest-environment jsdom
import { ACCENT_STORED_HEX } from "../generated/accents";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, beforeAll, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { clientI18n } from "../i18n/translator";
import type { SettingsCopy } from "../settingsCopy";
import { useShellStore } from "../store";
import type { FollowUpTarget } from "../ui";
import type { DispatchFn } from "../ws";
import { SettingsCopyButton } from "./SettingsCopy";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

// Mockup v3 (mission-121): the window's MacBook Pro copies onto the Mac mini this screen is.
const KEY = "ab".repeat(32);
const offered: SettingsCopy = {
  state: "offered",
  from: {
    appearance: { color_theme: "hide", theme: "dark", accent_hex: ACCENT_STORED_HEX.lime, font_size: 13, terminal_font_size: 14, terminal_font_family: "JetBrains Mono", rail_counts_shown: true },
    mission: { concurrency: 4, default_scope: "merge", clean_merged: true, default_strength: "thorough" },
    sleep_after: { hours: 12 },
    labs: { desk: true },
    agents: [{ agent: "claude-code", on: true }, { agent: "grok", on: true }],
    profiles: [{ agent: "codex", name: "opengateway", variables: ["OPENAI_API_KEY"] }],
  },
  rows: [
    { item: "appearance", same: false, outcome: null },
    { item: "mission", same: false, outcome: null },
    { item: "sleep_after", same: true, outcome: null },
    { item: "labs", same: false, outcome: null },
    { item: "agents", same: false, outcome: null, not_installed: ["grok"] },
    { item: "profiles", same: false, outcome: null },
  ],
  follow_ups: [],
};

const state = (copy: SettingsCopy | null, over: { viewerKey?: string | null; settings_copy?: boolean } = {}) => ({
  connection: "live" as const,
  viewerKey: over.viewerKey === undefined ? KEY : over.viewerKey,
  rest: {
    navigator: { devices: [], peers: [{ key: KEY, device_id: "mbp", name: "MacBook Pro", connected: true, opened_by: "active", settings_copy: over.settings_copy ?? true }] },
    status: { settings_copy: copy ? { [KEY]: copy } : {} },
  },
});

let language = "en";
beforeAll(async () => {
  language = clientI18n.language;
  await clientI18n.changeLanguage("ko");
});
afterAll(async () => {
  await clientI18n.changeLanguage(language);
});
afterEach(() => {
  document.body.innerHTML = "";
});

async function mount(next: ReturnType<typeof state>) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const events: Parameters<DispatchFn>[0][] = [];
  const opened: FollowUpTarget[] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  await act(async () => {
    useShellStore.setState(next as never);
    root.render(<TooltipProvider><SettingsCopyButton actions={actions} server="Mac mini" onOpenFollowUp={(target) => opened.push(target)} /></TooltipProvider>);
  });
  const q = (selector: string) => document.body.querySelector(selector) as HTMLElement | null;
  const press = async (selector: string) => {
    await act(async () => q(selector)!.click());
  };
  const copy = async (next: SettingsCopy) => {
    await act(async () => {
      const rest = useShellStore.getState().rest as never as { status: object };
      useShellStore.setState({ rest: { ...rest, status: { settings_copy: { [KEY]: next } } } } as never);
    });
  };
  return { events, opened, q, press, copy, unmount: async () => { await act(async () => root.unmount()); useShellStore.setState(saved, true); } };
}

it("offers no button on a computer's own window, or when either side runs a Hide without the copy", async () => {
  const own = await mount(state(null, { viewerKey: null }));
  expect(own.q("[data-settings-copy-open]")).toBeNull();
  await own.unmount();
  const older = await mount(state(null, { settings_copy: false }));
  expect(older.q("[data-settings-copy-open]")).toBeNull();
  await older.unmount();
});

it("asks the window's computer on the button, and says it is reading until the offer is in", async () => {
  const view = await mount(state(null));
  expect(view.q("[data-settings-copy-open]")?.textContent).toBe("MacBook Pro에서 설정 복사");
  await view.press("[data-settings-copy-open]");
  expect(view.events.map((event) => event.kind)).toEqual(["settings_copy_ask"]);
  expect(view.q("[data-settings-copy-asking]")?.textContent).toContain("MacBook Pro 설정을 읽는 중");
  // An earlier copy's result is not shown as this ask's preview.
  await view.copy({ ...offered, state: "applied" });
  expect(view.q("[data-settings-copy-asking]")).not.toBeNull();
  await view.copy({ state: "failed", from: null, rows: [], follow_ups: [] });
  expect(view.q("[data-settings-copy-failed]")?.textContent).toBe("MacBook Pro 설정을 읽지 못했어요.");
  await view.press("[data-settings-copy-ask-again]");
  expect(view.events.map((event) => event.kind)).toEqual(["settings_copy_ask", "settings_copy_ask"]);
  await view.unmount();
});

it("previews in three groups, dims what is the same, colors what is finished there, and copies the chosen items", async () => {
  const view = await mount(state(offered));
  await view.press("[data-settings-copy-open]");
  expect(view.q("[data-settings-copy-group='as_is']")?.textContent).toContain("그대로 복사돼요");
  expect(view.q("[data-settings-copy-group='finish']")?.textContent).toContain("복사하고 Mac mini에서 마저 해요");
  expect(view.q("[data-settings-copy-group='not_copied']")?.textContent).toContain("에이전트 로그인, GitHub 로그인, 봇, 휴대폰 · 기기 연결, 알림");
  expect(view.q("[data-settings-copy-row='appearance']")?.textContent).toContain("Hide · 어둡게 · 강조색 라임 · 글자 13 · 터미널 14 · JetBrains Mono");
  expect(view.q("[data-settings-copy-row='mission']")?.textContent).toContain("동시 4개 · 머지까지 · 꼼꼼하게");
  // Already the same: dimmed, says so, cannot be chosen, and the footer says it was left out.
  const same = view.q("[data-settings-copy-row='sleep_after']")!;
  expect(same.dataset.settingsCopySame).toBe("true");
  expect(same.className).toContain("opacity-(--opacity-dimmed)");
  expect(same.textContent).toContain("12시간 뒤 · 이미 같아요");
  expect(same.querySelector("button")?.hasAttribute("disabled")).toBe(true);
  expect(view.q("[data-settings-copy-same-note]")?.textContent).toBe("잠들기: 이미 같아서 빠졌어요");
  // Finished on the server, in the follow-up color.
  expect(view.q("[data-settings-copy-follow-up='agents']")?.textContent).toBe("Mac mini에 설치 안 됨: Grok · 설치한 뒤 켜요");
  expect(view.q("[data-settings-copy-follow-up='agents']")?.className).toContain("text-warning");
  expect(view.q("[data-settings-copy-follow-up='profiles']")?.textContent).toBe("키 값은 빼고 복사 · Mac mini에서 다시 넣어요");
  // The button counts what will be copied; unchecking one counts it out.
  expect(view.q("[data-settings-copy-apply]")?.textContent).toBe("5개 복사");
  await view.press("[data-settings-copy-row='labs'] button");
  expect(view.q("[data-settings-copy-apply]")?.textContent).toBe("4개 복사");
  await view.press("[data-settings-copy-apply]");
  expect(view.events.at(-1)).toMatchObject({ kind: "settings_copy_apply", payload: { items: ["appearance", "mission", "agents", "profiles"] } });
  await view.unmount();
});

it("shows one success line, each failed item with Retry, and what is left to do on the server", async () => {
  const view = await mount(state(offered));
  await view.press("[data-settings-copy-open]");
  await view.press("[data-settings-copy-apply]");
  // While the first copy is written the title says so, and nothing else.
  await view.copy({ ...offered, state: "applying" });
  expect(view.q("[data-settings-copy='result']")?.textContent).toContain("Mac mini에 복사하는 중");
  expect(view.q("[data-settings-copy-applying]")).toBeNull();
  const rows = offered.rows.map((row) => (row.same ? row : { ...row, outcome: row.item === "labs" ? ("failed" as const) : ("copied" as const) }));
  await view.copy({
    ...offered,
    state: "applied",
    rows,
    follow_ups: [
      { kind: "profile_variable", agent: "codex", profile: "opengateway", variable: "OPENAI_API_KEY" },
      { kind: "code_host_sign_in", host: "github", command: "gh auth login" },
    ],
  });
  expect(view.q("[data-settings-copy-copied]")?.textContent).toBe("✓4개 복사됨화면, 미션, 에이전트, 프로필");
  expect(view.q("[data-settings-copy-failed-item='labs']")?.textContent).toContain("복사하지 못했어요");
  await view.press("[data-settings-copy-retry='labs']");
  expect(view.events.at(-1)).toMatchObject({ kind: "settings_copy_apply", payload: { items: ["labs"] } });
  // A retry keeps the result in front, with one pending line.
  await view.copy({ ...offered, state: "applying", rows: rows.map((row) => (row.item === "labs" ? { ...row, outcome: null } : row)) });
  expect(view.q("[data-settings-copy-applying]")?.textContent).toContain("복사하는 중");
  expect(view.q("[data-settings-copy-copied]")).not.toBeNull();
  await view.copy({ ...offered, state: "applied", rows: rows.map((row) => (row.item === "labs" ? { ...row, outcome: "copied" } : row)), follow_ups: [{ kind: "code_host_sign_in", host: "github", command: "gh auth login" }, { kind: "profile_variable", agent: "codex", profile: "opengateway", variable: "OPENAI_API_KEY" }] });
  expect(view.q("[data-settings-copy-group='follow_ups']")?.textContent).toContain("Mac mini에서 할 일");
  expect(view.q("[data-settings-copy-todo='code_host_sign_in']")?.textContent).toContain("Mac mini에서 실행하세요gh auth login");
  expect(view.q("[data-settings-copy-todo='code_host_sign_in'] button[aria-label]")).not.toBeNull();
  expect(view.q("[data-settings-copy-todo='profile_variable']")?.textContent).toContain("프로필 opengateway 키 비어 있음OPENAI_API_KEY");
  // No agent's sign-in is left, so the result asks the core for no provider probe.
  expect(view.events.filter((event) => event.kind === "ai_settings")).toEqual([]);
  await view.press("[data-settings-copy-open-profile='opengateway']");
  expect(view.opened).toEqual([{ kind: "profile", agent: "codex", name: "opengateway" }]);
  // Opening the profile closes the copy.
  expect(view.q("[data-settings-copy]")).toBeNull();
  await view.unmount();
});

it("keeps the provider probe running while an agent's sign-in is left, so the line goes once the agent signs in there", async () => {
  const view = await mount(state(offered));
  await view.press("[data-settings-copy-open]");
  await view.press("[data-settings-copy-apply]");
  const done = offered.rows.map((row) => ({ ...row, outcome: row.same ? null : ("copied" as const) }));
  await view.copy({ ...offered, state: "applied", rows: done, follow_ups: [{ kind: "agent_sign_in", agent: "codex" }] });
  expect(view.q("[data-settings-copy-todo='agent_sign_in']")?.textContent).toContain("codex login");
  expect(view.events.filter((event) => event.kind === "ai_settings").map((event) => event.payload)).toEqual([{ observing: true }]);
  // Signed in there: the line is gone and so is the demand.
  await view.copy({ ...offered, state: "applied", rows: done, follow_ups: [] });
  expect(view.q("[data-settings-copy-todo='agent_sign_in']")).toBeNull();
  expect(view.events.filter((event) => event.kind === "ai_settings").map((event) => event.payload)).toEqual([{ observing: true }, { observing: false }]);
  await view.unmount();
});

// The store is one row copied as it is: its counts in the preview, each item
// that did not arrive with the store's own reason once it failed, a
// connection that ended as its own reason, and an MCP server whose keys are
// empty there as a line that opens it on this machine's Skills & MCP page.
it("copies the store as one row, names each item that did not arrive, and opens an MCP server whose keys are empty there", async () => {
  const withStore: SettingsCopy = {
    ...offered,
    from: {
      ...offered.from!,
      skills: [
        { kind: "skill", name: "archify", source: { kind: "git", url: "https://github.com/acme/archify" }, on: true, digest: "a" },
        { kind: "skill", name: "notes", source: { kind: "folder", path: "/skills/notes" }, on: true, digest: "b" },
        { kind: "mcp", name: "github", source: { kind: "pasted" }, on: true, digest: "c" },
      ] as never,
    },
    rows: [...offered.rows.slice(0, 4), { item: "skills", same: false, outcome: null }, ...offered.rows.slice(4)],
  };
  const view = await mount(state(withStore));
  await view.press("[data-settings-copy-open]");
  const row = view.q("[data-settings-copy-row='skills']")!;
  // Finished on the server like a profile: its MCP servers' key values are typed again there.
  expect(row.closest("[data-settings-copy-group]")?.getAttribute("data-settings-copy-group")).toBe("finish");
  expect(view.q("[data-settings-copy-follow-up='skills']")?.textContent).toBe("MCP 키 값은 빼고 복사 · Mac mini에서 다시 넣어요");
  expect(row.textContent).toContain("스킬·MCP");
  expect(row.textContent).toContain("스킬 2개 · MCP 1개");
  await view.press("[data-settings-copy-apply]");
  expect(view.events.at(-1)).toMatchObject({ kind: "settings_copy_apply", payload: { items: ["appearance", "mission", "labs", "skills", "agents", "profiles"] } });
  const ended = (skills: SettingsCopy["rows"][number]): SettingsCopy => ({ ...withStore, state: "applied", rows: withStore.rows.map((one) => (one.item === "skills" ? skills : { ...one, outcome: one.same ? null : "copied" })) });
  await view.copy({ ...ended({ item: "skills", same: false, outcome: "failed", not_copied: [{ kind: "skill", name: "archify", cause: "no_access" }] }), follow_ups: [{ kind: "mcp_key", server: "github", key: "GITHUB_TOKEN" }] });
  // Each item that did not arrive on its own line, then what of the store did.
  expect([...view.q("[data-settings-copy-failed-why='skills']")!.children].map((line) => line.textContent)).toEqual(["archify · 읽을 수 없어요. 비공개일 수 있어요", "나머지도 복사했어요 · 스킬 1개 · MCP 1개"]);
  expect(view.q("[data-settings-copy-todo='mcp_key']")?.textContent).toContain("MCP github 키 비어 있음GITHUB_TOKEN");
  await view.copy(ended({ item: "skills", same: false, outcome: "failed", failure: "connection_ended" }));
  expect(view.q("[data-settings-copy-failed-why='skills']")?.textContent).toBe("Mac mini에 연결이 끊겨서 못 했어요");
  await view.press("[data-settings-copy-retry='skills']");
  expect(view.events.at(-1)).toMatchObject({ kind: "settings_copy_apply", payload: { items: ["skills"] } });
  await view.copy({ ...ended({ item: "skills", same: false, outcome: "copied" }), follow_ups: [{ kind: "mcp_key", server: "github", key: "GITHUB_TOKEN" }] });
  await view.press("[data-settings-copy-open-mcp='github']");
  expect(view.opened).toEqual([{ kind: "mcp", server: "github" }]);
  expect(view.q("[data-settings-copy]")).toBeNull();
  await view.unmount();
});
