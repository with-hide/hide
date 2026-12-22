// @vitest-environment jsdom
// The usage at the head of the 에이전트 list (docs/ui-behavior/phone-app.md), through the frames a computer sends.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { LimitCell } from "../generated/hided-ws";
import { clientI18n } from "../i18n/translator";
import { ListScreen } from "./App";
import { HOSTS_KEY } from "./hosts";
import type { Presence } from "./presence";
import type { PhoneUsage } from "./protocol";
import { applyFrame, dropUnheard, patch, usePhone } from "./store";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

const MAC = { room: "a".repeat(43), name: "MacBook" };
const MINI = { room: "b".repeat(43), name: "Mini.local" };
const initial = usePhone.getState();
let container: HTMLDivElement;
let root: Root;
beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // The ages and resets below are read against this moment.
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
  vi.setSystemTime(new Date(2026, 11, 22, 9, 0, 0));
  await clientI18n.changeLanguage("en");
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  patch({ screen: "app", connected: true, macName: "MacBook", groups: [], devices: [] });
});
afterEach(async () => {
  await act(async () => root.unmount());
  usePhone.setState(initial, true);
  localStorage.clear();
  document.body.innerHTML = "";
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const read = (used: number, over: Partial<Extract<LimitCell, { state: "reading" }>> = {}): LimitCell => ({
  state: "reading", freshness: "fresh", observed_at_ms: Date.now() - 125_000,
  value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: Date.now() / 1000 + 3 * 86_400 } }] }, ...over,
});
const usage = (agents: PhoneUsage["agents"], pinned = agents.map((row) => row.agent)): PhoneUsage => ({ preferences: { pinned: pinned.map((agent) => ({ agent, window: "weekly" })), hidden: [] }, agents });
const group = () => container.querySelector<HTMLElement>("[data-phone-usage]");
const rings = () => [...container.querySelectorAll<HTMLElement>("[data-phone-usage-ring]")].map((ring) => [ring.dataset.phoneUsageRing, ring.dataset.phoneUsageTone, ring.querySelector("[data-gauge-fill]")!.getAttribute("data-gauge-fill"), ring.textContent]);
const sheet = () => document.querySelector<HTMLElement>("[data-phone-usage-sheet]");

it("draws the pinned agents' rings by the desktop's tones with no number, says them in words, and opens each account's windows", async () => {
  await act(async () => root.render(<ListScreen hosted={false} />));
  expect(group()).toBeNull();
  await act(async () => applyFrame({ type: "usage", ...usage([
    { agent: "claude", limits: read(69), profiles: [{ label: "work", limits: read(91, { freshness: "stale", observed_at_ms: Date.now() - 3_700_000 }) }] },
    { agent: "codex", limits: read(70) }, { agent: "agy", limits: read(90) },
  ]) }));
  expect(rings()).toEqual([["claude", "success", "69", ""], ["codex", "warning", "70", ""], ["agy", "danger", "90", ""]]);
  expect(group()!.getAttribute("aria-label")).toBe("Usage, Claude Code 7 days 69%, Codex 7 days 70%, Antigravity 7 days 90%");
  await act(async () => group()!.click());
  expect(sheet()!.querySelector("[data-phone-usage-computer]")!.firstElementChild!.textContent).toBe("MacBook· 2 min. ago");
  const claude = sheet()!.querySelector('[data-phone-usage-agent="claude"]')!;
  const accounts = [...claude.querySelectorAll<HTMLElement>("[data-phone-usage-account]")];
  expect(accounts.map((account) => [account.querySelector("h4")!.textContent, account.querySelector("[data-usage-value]")!.textContent, account.querySelector("[data-phone-usage-stale]")?.textContent])).toEqual([["Default", "69% used", undefined], ["work", "91% used", "Not refreshed · read 1 hr. ago"]]);
  expect(accounts[0]!.querySelector("[data-usage-reset]")!.textContent).toMatch(/^Resets Fri 9:00\sAM$/);
  // One account alone goes unnamed.
  expect(sheet()!.querySelector('[data-phone-usage-agent="codex"] h4')).toBeNull();
});

it("groups the sheet by computer on 모든 기기, and draws nothing for one that sends no usage", async () => {
  localStorage.setItem(HOSTS_KEY, JSON.stringify([MAC, MINI].map((host) => ({ ...host, noiseKey: "k".repeat(43), credential: "c", protocol: 5, lastSeen: null }))));
  patch({ deviceConnect: true, listScope: "all", usage: usage([{ agent: "claude", limits: read(20) }]) });
  let tell: (presence: Presence) => void = () => {};
  const watch = (_: unknown, changed: (presence: Presence) => void) => { tell = changed; return () => {}; };
  await act(async () => root.render(<ListScreen hosted gathered={{ room: MAC.room, watch }} />));
  await act(async () => { await Promise.resolve(); });
  await act(async () => tell({ online: true, lastSeen: 1, gathered: [] }));
  expect(rings().map(([agent]) => agent)).toEqual(["claude"]);
  await act(async () => group()!.click());
  const listed = () => [...sheet()!.querySelectorAll<HTMLElement>("[data-phone-usage-computer]")].map((one) => [one.querySelector("p > span")!.textContent, [...one.querySelectorAll<HTMLElement>("[data-phone-usage-agent]")].map((agent) => agent.dataset.phoneUsageAgent)]);
  expect(listed()).toEqual([["MacBook", ["claude"]]]);
  await act(async () => tell({ online: true, lastSeen: 1, gathered: [], usage: usage([{ agent: "claude", limits: read(75) }, { agent: "codex", limits: read(5) }]) }));
  expect(rings().map(([agent, tone]) => [agent, tone])).toEqual([["claude", "warning"], ["codex", "success"]]);
  expect(listed()).toEqual([["MacBook", ["claude"]], ["Mini", ["claude", "codex"]]]);
});

it("closes the open sheet when its last window resets, and forgets the usage of a computer that came back and sent none", async () => {
  await act(async () => root.render(<ListScreen hosted={false} />));
  const hello = (over: { look_code?: true }) => applyFrame({ type: "hello", mac_name: "MacBook", phone_id: "p", name: null, vapid_public_key: "", notifications: "off", ...over });
  await act(async () => { hello({ look_code: true }); applyFrame({ type: "usage", ...usage([{ agent: "claude", limits: read(40) }]) }); });
  await act(async () => group()!.click());
  expect(sheet()).not.toBeNull();
  vi.setSystemTime(new Date(2026, 11, 26, 9, 0, 0));
  await act(async () => { vi.advanceTimersByTime(1000); });
  expect([sheet(), group()]).toEqual([null, null]);
  // A new reading brings the rings back, not the sheet; a reconnect keeps them until the computer said everything anew without them, as an older build does.
  await act(async () => applyFrame({ type: "usage", ...usage([{ agent: "claude", limits: read(5) }]) }));
  expect([sheet(), rings().length]).toEqual([null, 1]);
  await act(async () => hello({ look_code: true }));
  expect(rings()).toHaveLength(1);
  await act(async () => { dropUnheard(); });
  expect(group()).toBeNull();
});
