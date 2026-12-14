// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "../../actions";
import type { AccessConnection, DeskThreadRow } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { GlanceConnections } from "./glance-connections";

// Operator 2026-12-06: a bot's connections part is drawn by the parts every 개요 part uses, its name after its icon with
// `＋ 연결하기` at its right and one quiet line with none (PRD external-connections B1, B5), and a connection row's
// right-click opens the menu its `⋯` holds. Mission-156 (E3, Doop frame ⑤) names it `다른 곳에서 온 대화`, one row per
// place, the bot's hotkey conversation first.

const BOT = { id: "b1", face: { default: false, name: "강의준비", look: null, photo: null } };
const hermes: AccessConnection = { id: "c1", name: "Hermes", mode: { kind: "bot", bot: "b1" }, program: "/usr/local/bin/hermes", created_ms: 0, last_used_ms: Date.now() - 3 * 60_000, post_count: 4, agent_count: 0, mission_count: 0 };

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(connections: AccessConnection[], actions: Partial<Actions> = {}, own = true, sources: DeskThreadRow[] = []) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><GlanceConnections bot={BOT} sources={sources} connections={connections} invites={[]} machine="computer" own={own} actions={actions as Actions} /></TooltipProvider>));
}
const head = () => document.querySelector("[data-desk-glance-part='connections'] > h3")!;
const items = () => [...document.querySelectorAll<HTMLElement>("[role='menuitem']")].map((item) => item.textContent);

it("names the part as the automations part is named, its icon in the icon's column and `＋ 연결하기` at its right, with one line while there is none", async () => {
  await render([]);
  expect(head().getAttribute("data-desk-glance-head")).toBe("true");
  expect(head().querySelector("[data-desk-glance-slot] svg")).not.toBeNull();
  expect(head().textContent).toBe("From elsewhereConnect");
  expect(document.querySelector("[data-desk-glance-connections-empty]")?.textContent).toBe("An outside AI talks to this bot");
});

it("counts the connections dim beside the name and opens a row's menu on a right-click, its Disconnect acting at once", async () => {
  const revokeAccess = vi.fn();
  const openSettings = vi.fn();
  await render([hermes], { revokeAccess, openSettings });
  expect(head().textContent).toBe("From elsewhere 1Connect");
  expect(head().querySelector("[data-desk-glance-count]")?.className).toContain("text-muted-foreground");
  expect(document.querySelector("[data-desk-glance-connections-empty]")).toBeNull();
  const row = document.querySelector("[data-desk-glance-connection='c1']")!;
  await act(async () => { row.querySelector<HTMLElement>("[data-connection-face]")!.click(); });
  expect(openSettings).not.toHaveBeenCalled();
  // The letter face stands in the icon's column, so the name stands on the part's name.
  expect(row.querySelector("[data-desk-glance-slot] [data-connection-face]")).not.toBeNull();
  await act(async () => { row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(items()).toEqual(["Disconnect"]);
  await act(async () => [...document.querySelectorAll<HTMLElement>("[role='menuitem']")].find((item) => item.textContent === "Disconnect")!.click());
  expect(revokeAccess).toHaveBeenCalledWith("c1");
  expect(openSettings).not.toHaveBeenCalled();
});

it("keeps the connection readable without controls in another computer's window", async () => {
  await render([hermes], {}, false);
  const row = document.querySelector("[data-desk-glance-connection]")!;
  expect(row.textContent).toContain("Hermes");
  expect(row.querySelector("button")).toBeNull();
  expect(head().querySelector("button")).toBeNull();
  await act(async () => { row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(items()).toEqual([]);
});

it("lists the bot's hotkey conversation first, counted with the connections, saying a new answer, and a press opens it", async () => {
  const openDeskThread = vi.fn();
  const hotkey = { number: 9, bot: "b1", source: "hotkey", title: "캘린더에 넣기", unread: true, last_at_unix_ms: Date.now() - 60_000 } as DeskThreadRow;
  await render([hermes], { openDeskThread }, true, [hotkey]);
  expect(head().textContent).toBe("From elsewhere 2Connect");
  const rows = [...document.querySelectorAll("[data-desk-glance-source], [data-desk-glance-connection]")];
  expect(rows.map((row) => row.getAttribute("data-desk-glance-source") ?? row.getAttribute("data-desk-glance-connection"))).toEqual(["hotkey", "c1"]);
  const row = document.querySelector<HTMLElement>("[data-desk-glance-source='hotkey']")!;
  expect(row.textContent).toContain("Hotkey");
  expect(row.textContent).toContain("캘린더에 넣기");
  expect(row.querySelector("[data-desk-glance-source-new]")?.getAttribute("aria-label")).toBe("New answer");
  await act(async () => row.click());
  expect(openDeskThread).toHaveBeenCalledWith(9, "b1");
});

it("shows a core's hotkey conversation without the way to connect where connections cannot be made", async () => {
  const hotkey = { number: 3, bot: "b1", source: "hotkey", title: "질문", unread: false, last_at_unix_ms: Date.now() } as DeskThreadRow;
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><GlanceConnections bot={BOT} sources={[hotkey]} connections={[]} invites={[]} machine="computer" own connectable={false} actions={{} as Actions} /></TooltipProvider>));
  expect(head().textContent).toBe("From elsewhere 1");
  expect(document.querySelector("[data-desk-glance-source-new]")).toBeNull();
});
