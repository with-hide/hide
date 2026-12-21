// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import type { AgentUsage, UsagePreferences, WindowOutcome } from "../generated/hided-ws";
import { clientI18n } from "../i18n/translator";
import type { SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { UsageTab } from "./UsageTab";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
afterEach(() => { document.body.innerHTML = ""; });

const open: WindowOutcome = { state: "open", used_percent: 11, resets_at_s: 4_000_000_000 };
const unreadableWeek = (agent: string): AgentUsage => ({ agent, consumption: { state: "unsupported" }, limits: { state: "reading", freshness: "fresh", observed_at_ms: 1000, value: { windows: [
  { kind: "five_hour", scope: { kind: "all" }, outcome: open },
  { kind: "weekly", scope: { kind: "all" }, outcome: { state: "unreadable", cause: "format_changed" } },
] } } });

async function renderTab(agents: AgentUsage[], pinned: UsagePreferences["pinned"]) {
  const sent: { kind: string; payload: unknown }[] = [];
  useShellStore.setState({ connection: "live", usage: { nodes: [{ node: "local", agents, history: null }] }, rest: { ui_state: { usage: { pinned, hidden: [] } } } as unknown as SnapshotRest });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => { await clientI18n.changeLanguage("en"); root.render(<UsageTab actions={createActions((event) => { sent.push(event); })} />); });
  const row = (agent: string) => container.querySelector<HTMLElement>(`[data-usage-agent="${agent}"] [data-usage-pin-row="weekly"]`)!;
  return { sent, row, toggle: (agent: string) => row(agent).querySelector<HTMLButtonElement>('[role="switch"]')!, root };
}

// docs/ui-behavior/settings.md, Usage settings: a window that could not be read keeps its row for every agent with limits.
it.each(["claude", "antigravity"])("lets the operator switch off %s's pinned week that could not be read", async (agent) => {
  const tab = await renderTab([unreadableWeek(agent)], [{ agent, window: "weekly" }]);
  try {
    expect(tab.row(agent).textContent).toContain("Unavailable");
    expect(tab.toggle(agent).getAttribute("aria-checked")).toBe("true");
    await act(async () => tab.toggle(agent).click());
    expect(tab.sent).toEqual([expect.objectContaining({ kind: "usage_pin_set", payload: { agent, window: "weekly", enabled: false } })]);
  } finally { await act(async () => tab.root.unmount()); }
});

it("offers no pin on a week that could not be read, and does not blame the three-chip limit", async () => {
  const tab = await renderTab([unreadableWeek("claude")], [{ agent: "claude", window: "five_hour" }, { agent: "codex", window: "five_hour" }, { agent: "codex", window: "weekly" }]);
  try {
    expect(tab.row("claude").textContent).toContain("Unavailable");
    expect(tab.toggle("claude").disabled).toBe(true);
    expect(tab.row("claude").querySelector("[data-usage-pin-limit]")).toBeNull();
  } finally { await act(async () => tab.root.unmount()); }
});
