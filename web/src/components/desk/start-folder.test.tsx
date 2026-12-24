// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { StartFolder } from "./start-folder";

// mission-134 decisions 8, 9 (Doop `2MhprVVwTe` ②, ⑤): `시작 폴더 정하기` lists Hide's projects with their folders and
// `프로젝트 추가…` under a rule, a pick saved at once; with no project the button is `프로젝트 추가`.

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
async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(node));
}
const press = (target: Element) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });

it("lists Hide's projects with their folders, then `프로젝트 추가…` under a rule, and a pick names its project", async () => {
  const picked = vi.fn();
  const added = vi.fn();
  await render(<StartFolder projects={[{ id: "w-ide", label: "herdr-ide", path: "/Users/me/projects/herdr-ide" }, { id: "w-cr", label: "creator", path: "/Users/me/creator" }]} error={null} onPick={picked} onAdd={added} />);
  expect(document.querySelector("[data-desk-glance-start-folder]")?.textContent).toContain("Pick a folder and this bot starts its work there.");
  await press(document.querySelector("[data-desk-glance-start-pick]")!);
  const menu = document.querySelector<HTMLElement>("[data-desk-glance-start-menu]")!;
  expect([...menu.querySelectorAll<HTMLElement>("[role='menuitem']")].map((item) => item.textContent)).toEqual(["herdr-ide/Users/me/projects/herdr-ide", "creator/Users/me/creator", "Add a project…"]);
  expect(menu.querySelector("[role='separator']")).not.toBeNull();
  await press(menu.querySelector("[data-desk-glance-start-project='w-cr']")!);
  expect([picked.mock.calls, added.mock.calls.length]).toEqual([[["w-cr"]], 0]);
});

it("offers `프로젝트 추가` alone when Hide has no project", async () => {
  const added = vi.fn();
  await render(<StartFolder projects={[]} error={null} onPick={vi.fn()} onAdd={added} />);
  expect(document.querySelector("[data-desk-glance-start-pick]")).toBeNull();
  const add = document.querySelector<HTMLButtonElement>("[data-desk-glance-start-add]")!;
  expect(add.textContent).toBe("Add a project");
  await act(async () => add.click());
  expect(added).toHaveBeenCalledTimes(1);
});

// Review round 1, M5: a pick the core refused is said under the button, as the bot settings say it.
it("says a start folder the core did not take under the button", async () => {
  await render(<StartFolder projects={[{ id: "w-cr", label: "creator", path: "/Users/me/creator" }]} error="Couldn't set the start folder: Try again." onPick={vi.fn()} onAdd={vi.fn()} />);
  expect(document.querySelector("[data-desk-glance-start-error]")?.textContent).toBe("Couldn't set the start folder: Try again.");
});
