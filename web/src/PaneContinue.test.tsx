// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { createActions } from "./actions";
import { AGENT_ADAPTERS } from "./agentAdapters";
import { TooltipProvider } from "./components/ui/tooltip";
import type { UsageSnapshot } from "./generated/hided-ws";
import { initializeInterfaceI18n } from "./i18n/instance";
import { PaneAskMark } from "./PaneAskRow";
import { PaneHeaderBand } from "./PaneHeaderBand";
import type { AgentLimitStop } from "./generated/snapshot";
import type { PaneHeader, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import type { DispatchFn } from "./ws";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const saved = useShellStore.getState();
let root: Root | null = null;
const unmount = async () => { await act(async () => root?.unmount()); root = null; document.body.innerHTML = ""; };
afterEach(async () => {
  await unmount();
  useShellStore.setState(saved, true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const NOW = new Date(2026, 11, 29, 13, 0).getTime();
const at = (hour: number, minute: number) => new Date(2026, 11, 29, hour, minute).getTime() / 1000;
const window = (kind: string, used_percent: number, resets_at_s: number) => ({ kind, scope: { kind: "all" }, outcome: { state: "open", used_percent, resets_at_s } });
const limits = (...windows: unknown[]) => ({ state: "reading", value: { windows } });

/** The pane of a Claude at its limit in the account `first`, on a machine that also has `second`, the agent's own and the agents `installed`. */
async function mount(stop: Partial<AgentLimitStop>, mode: "one_line" | "off" = "one_line", installed: readonly string[] = []) {
  const accounts = ["first", "second"];
  const limit_stop = { current: "first", elsewhere: ["default", "second"], known: [], ...stop };
  vi.useFakeTimers({ now: NOW });
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  initializeInterfaceI18n("en");
  const profiles = accounts.map((id) => ({ id, kind: "claude-code", name: id, account: `/accounts/${id}`, program: null, env_keys: [], version: 1 }));
  const codexWork = { ...profiles[0]!, id: "codex-work", kind: "codex", name: "work" };
  const missing = AGENT_ADAPTERS.map((row) => row.id).filter((id) => id !== "claude-code" && !installed.includes(id));
  const subject = { cause: "screen", asks: "usage_limit" } as const;
  const agent = legacyAgentRow({ pane_id: "p1", agent_kind: "claude", demand: "error", ask_subject: subject, limit_stop });
  const rest = {
    navigator: { siblings_shown: 5, devices: [{ id: agent.device_id, kind: "local", kit: { agents: missing.map((id) => ({ id, availability: "not_installed" })), profiles: { state: "listed", version: 1, profiles: [...profiles, codexWork], defaults: {} } } }] },
    status: { pane_focus_request: null },
    ui_state: { pane_turn_row_mode: mode },
  } as unknown as SnapshotRest;
  const usage = { nodes: [{ node: agent.device_id, agents: [{ agent: "claude", limits: limits(window("weekly", 36, at(23, 0))), profiles: [
    { id: "first", limits: limits(window("five_hour", 100, at(14, 30)), window("weekly", 60, at(23, 0))) },
    { id: "second", limits: limits(window("weekly", 12, at(23, 0))) },
  ] }] }] } as unknown as UsageSnapshot;
  useShellStore.setState({ agents: [agent], rest, usage });
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const header: PaneHeader = { working: false, notice: null, progress: null, band: { kind: "blocked", reason: null, since_unix_ms: null, action: null, more: 0, subject } };
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => root!.render(<TooltipProvider><PaneAskMark paneId="p1" header={header} actions={actions} /><PaneHeaderBand paneId="p1" header={header} actions={actions} /></TooltipProvider>));
  const button = () => container.querySelector<HTMLButtonElement>("[data-pane-continue]");
  const pick = async (profile: string) => {
    await act(async () => { button()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
    await act(async () => { document.querySelector<HTMLElement>(`[data-pane-continue-to="${profile}"]`)!.click(); });
  };
  return { container, button, pick, events, said: () => container.querySelector("[data-pane-ask-text]")!.textContent };
}

const asked = () => document.querySelector("[data-pane-continue-ask]");
const moved = (profile: string) => [{ schema_version: 2, kind: "agent_continue", payload: { pane_id: "p1", profile } }];

it("says when the account opens again and asks once before a conversation goes to another account", async () => {
  const { container, pick, events, said } = await mount({});
  expect(container.querySelector("[data-pane-ask-lead]")!.textContent).toBe("Blocked");
  expect(said()).toMatch(/^Usage limit · opens again at 2:30\sPM$/u);
  await pick("second");
  expect(events).toEqual([]);
  expect(asked()!.textContent).toContain("Continue with second?");
  await act(async () => { [...asked()!.querySelectorAll("button")].at(-1)!.click(); });
  expect(events).toEqual(moved("second"));
});

it("goes at once to an account the operator let a conversation go to before, and offers every account but its own", async () => {
  const { pick, events } = await mount({ known: ["second"] });
  await pick("second");
  expect(asked()).toBeNull();
  expect(events).toEqual(moved("second"));
});

it("says why the last move did not happen, and offers nothing where the agent has one account", async () => {
  const { said } = await mount({ known: ["second"], failed: { to: "second", code: "agent_switch_not_copied" } });
  expect(said()).toBe("Could not open it on second · the conversation is still here");
  await unmount();
  const signedOut = await mount({ failed: { to: "second", code: "profile_signed_out" } });
  expect(signedOut.said()).toBe("Not moved: second needs a sign-in");
  await unmount();
  expect((await mount({ elsewhere: [] })).button()).toBeNull();
});

it("stands on the head while the View menu draws no second row", async () => {
  const { container, pick, events } = await mount({ known: ["second"] }, "off");
  expect(container.querySelector("[data-pane-header-band]")).toBeNull();
  await pick("second");
  expect(events).toEqual(moved("second"));
});

it("says only where the conversation goes while it moves", async () => {
  const { container, button } = await mount({ moving: { to: "second" } });
  expect(container.querySelector("[data-pane-own-progress]")!.textContent).toBe("Moving to second");
  expect(button()).toBeNull();
});

it("says that every account is at its limit once each refused the agent", async () => {
  const { said, button } = await mount({ spent: true });
  expect(said()).toBe("Every account is at its limit");
  expect(button()).not.toBeNull();
});

it("offers the other agents its machine has under its accounts, and asks once before its work goes to one", async () => {
  const { button, pick, events } = await mount({ known_agents: ["codex/codex-work"] }, "one_line", ["codex"]);
  await act(async () => { button()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  const offered = [...document.querySelectorAll("[data-pane-continue-to]")].map((row) => row.getAttribute("data-pane-continue-to"));
  expect(offered).toEqual(["default", "second", "codex/default", "codex/codex-work"]);
  await act(async () => { document.querySelector<HTMLElement>('[data-pane-continue-to="codex/default"]')!.click(); });
  expect(events).toEqual([]);
  expect(asked()!.textContent).toContain("Continue in Codex?");
  await act(async () => { [...asked()!.querySelectorAll("button")].at(-1)!.click(); });
  const handed = (profile: string) => ({ schema_version: 2, kind: "agent_continue", payload: { pane_id: "p1", profile, agent: "codex" } });
  expect(events).toEqual([handed("default")]);
  await pick("codex/codex-work");
  expect(events).toEqual([handed("default"), handed("codex-work")]);
});

it("offers another agent where the agent has one account, and names it while and after its work moves", async () => {
  expect((await mount({ elsewhere: [] }, "one_line", ["codex"])).button()).not.toBeNull();
  await unmount();
  const failed = await mount({ failed: { agent: "codex", to: "work", code: "agent_switch_not_opened" } });
  expect(failed.said()).toBe("Could not open it on Codex work · the conversation is still here");
  await unmount();
  const { container } = await mount({ moving: { agent: "codex", to: null } });
  expect(container.querySelector("[data-pane-own-progress]")!.textContent).toBe("Handing over to Codex");
});
