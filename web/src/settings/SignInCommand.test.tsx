// @vitest-environment jsdom
// Settings › Hide AI's and Settings › Agents' sign-in rows show the agent's own
// sign-in command from its definition with Copy, as the GitHub page shows
// `gh auth login`, in every interface language (mission-121 c2;
// docs/ui-behavior/settings.md, Hide AI; settings-language-devices-agents.md).
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { emptyScope } from "../../test/legacyAgentScope";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { clientI18n } from "../i18n/translator";
import type { AiProvider, KitAgent, KitPiece } from "../snapshot";
import { useShellStore } from "../store";
import type { DispatchFn } from "../ws";
import { AgentsTab } from "./AgentsTab";
import { HideAiTab } from "./HideAiTab";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  Element.prototype.scrollIntoView = () => {};
});

const ok: KitPiece = { state: "installed", why: null, location: null, repairs: false };
const codexAgent: KitAgent = { id: "codex", label: "Codex", availability: "available", enabled: true, chosen: true, skill: ok, hook: ok, doc_url: "", partial: false, features: [], sessions: null, update: null };
const codexSignedOut = { id: "codex", label: "Codex", agent: "codex", state: "needs_login", headline: "", message: null, installed: true, selectable: false, retry_at_ms: null, model: "", models: [], models_fixed: false, cli_default: false, models_unavailable_reason: null, device_id: null, login_checked: true, weekly: null, past_limit: false } as AiProvider;

const state = () => ({
  connection: "live" as const,
  rest: {
    status: { background_ai: { enabled: true, provider: null, chosen: false, providers: [codexSignedOut], fallback: [], refusal: null, unavailable_reason: null } },
    navigator: {
      focused_device_id: "local",
      devices: [{ agent_scope: emptyScope(), id: "local", label: null, machine_name: "Mac mini", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, kit: { unavailable: null, busy: false, components: [], agents: [codexAgent], offers_reinstall: false, problems: [], shares_account_with: null, profiles: { state: "listed", version: 3, profiles: [], defaults: {} } } }],
      workspaces: [],
    },
    ui_state: { issue_settings: { ai_worktree_name: true, closes_instruction: true } },
  },
});

// Each language's words, from the catalogs' own translations of the lines the rows already had.
const WORDS = {
  en: { line: "Sign in to Codex to use Hide AI", run: "Run in a terminal", copy: "Copy", signedOut: "Sign-in needed" },
  ko: { line: "Codex에 로그인하면 Hide AI를 쓸 수 있어요", run: "터미널에서 실행하세요", copy: "복사", signedOut: "로그인 필요" },
  "zh-CN": { line: "登录 Codex 后即可使用 Hide AI", run: "在终端中运行", copy: "复制", signedOut: "需要登录" },
  ja: { line: "Codexにログインすると Hide AI を使えます", run: "ターミナルで実行してください", copy: "コピー", signedOut: "サインインが必要" },
} as const;

let language = "en";
beforeAll(() => {
  language = clientI18n.language;
});
afterAll(async () => {
  await clientI18n.changeLanguage(language);
});
afterEach(() => {
  document.body.innerHTML = "";
});

async function mount(tab: "hideAi" | "agents") {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  await act(async () => {
    useShellStore.setState(state() as never);
    root.render(<TooltipProvider>{tab === "hideAi" ? <HideAiTab actions={actions} /> : <AgentsTab actions={actions} />}</TooltipProvider>);
  });
  const q = (selector: string) => container.querySelector(selector) as HTMLElement | null;
  return { q, events, unmount: async () => { await act(async () => root.unmount()); useShellStore.setState(saved, true); } };
}

describe.each(Object.entries(WORDS))("in %s", (lang, words) => {
  beforeAll(async () => {
    await clientI18n.changeLanguage(lang);
  });

  it("Hide AI's sign-in line is followed by the agent's sign-in command with Copy", async () => {
    const tab = await mount("hideAi");
    expect(tab.q("[data-ai-sign-in]")?.textContent).toBe(words.line);
    const row = tab.q('[data-sign-in-command="codex"]')!;
    expect(row.textContent).toBe(`${words.run}codex login`);
    expect(row.querySelector(`button[aria-label="${words.copy}"]`)).not.toBeNull();
    await tab.unmount();
  });

  it("the Agents page says a signed-out agent needs its sign-in, with the command and Copy", async () => {
    const tab = await mount("agents");
    const row = tab.q('[data-profile-sign-in="codex"]')!;
    expect(row.textContent).toBe(`!${words.signedOut}${words.run}codex login`);
    expect(row.querySelector(`button[aria-label="${words.copy}"]`)).not.toBeNull();
    await tab.unmount();
  });
});

it("says it on the default account's own row where there are others, and signs in to that account whichever starts by default", async () => {
  await clientI18n.changeLanguage("en");
  const work = { id: "p-work", kind: "codex", name: "work", account: "/a/work", program: null, env_keys: [], version: 1, install: "own", folder: "/a/work", hook: ok, skill: ok, startable: true, login: "signed_in" };
  const tab = await mount("agents");
  await act(async () => {
    const rest = structuredClone(useShellStore.getState().rest) as never as ReturnType<typeof state>["rest"];
    Object.assign(rest.navigator.devices[0]!.kit.profiles, { profiles: [work], defaults: { codex: "p-work" } });
    Object.assign(rest.navigator, { workspaces: [{ agent_scope: emptyScope(), id: "w", label: "blog", path: "/blog", device_id: "local", temporary: false, registered: true, checkouts: [{ id: "c", workspace_id: "w", label: "main", path: "/blog", exists: true, is_primary: true }] }] });
    useShellStore.setState({ rest } as never);
  });
  expect(tab.q("[data-profile-sign-in]")).toBeNull();
  expect(tab.q('[data-profile-row="p-work"] [data-profile-state]')).toBeNull();
  await act(async () => tab.q('[data-profile-row="default"] [data-profile-action="open"]')!.click());
  const starts = tab.events.filter((event) => event.kind === "agent_start_in_checkout").map((event) => event.payload);
  expect(starts).toEqual([expect.objectContaining({ checkout_path: "/blog", provider: "codex", profile: "default" })]);
  await tab.unmount();
});

it("shows no command line where Hide AI reads the agent as signed in", async () => {
  await clientI18n.changeLanguage("en");
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const tab = await mount("agents");
  await act(async () => {
    const rest = useShellStore.getState().rest as never as ReturnType<typeof state>["rest"];
    useShellStore.setState({ rest: { ...rest, status: { background_ai: { ...rest.status.background_ai, providers: [{ ...codexSignedOut, state: "ready", selectable: true }] } } } } as never);
  });
  expect(tab.q("[data-profile-sign-in]")).toBeNull();
  await tab.unmount();
});
