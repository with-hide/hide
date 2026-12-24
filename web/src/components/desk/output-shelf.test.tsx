// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskOutput } from "../../desk";
import type { SessionPull } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { SessionPrMark, SessionViews, viewWhere } from "./output-shelf";

// Expected answers are PRD desk-own-desk D-08, D-17, D-18, B21-B27 (shelf 안 1), the chips now on the session's head
// (operator decision 2026-12-10, mockup B of thread #80).

const output = (id: string, kind: Exclude<DeskOutput["kind"], "pr">, seen: boolean, path = `/repo/docs/${id}`): DeskOutput => ({ id, kind, label: id, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: kind === "page" ? null : path, url: kind === "page" ? "http://127.0.0.1:4399/report" : null });
const pull = (number: number): SessionPull => ({ url: `https://github.com/o/r/pull/${number}`, number, title: `change ${number}`, state: "mergeable", own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null });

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

async function render(outputs: DeskOutput[], pulls: SessionPull[], opened: string[], more = false) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  const onOpen = (one: DeskOutput) => opened.push(one.id);
  await act(async () => root.render(
    <TooltipProvider>
      <SessionViews outputs={outputs} more={more} onOpen={onOpen} />
      <SessionPrMark outputs={outputs} pulls={pulls} onOpen={onOpen} onPull={(one, external) => opened.push(`${external ? "github " : ""}#${one.number}`)} />
    </TooltipProvider>,
  ));
  return host;
}

/** Opens a chip's floating list as a key press does (Radix opens a menu on pointer down or Enter); `within` is the shelf it is on. */
async function openList(selector: string, within: ParentNode = document) {
  await act(async () => within.querySelector<HTMLElement>(selector)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
}

/** A pull request as the shelf names it, its number after `#`. */
const pr = (number: number) => `#${number}`;
const rows = () => Array.from(document.querySelectorAll<HTMLElement>("[data-desk-view-row]")).map((row) => row.dataset.deskViewRow);

it("is the pane head's one views chip, its icon dotted while any View is not looked at, and the PR mark beside it (B21)", async () => {
  const host = await render([output("a.png", "image", false), output("b.md", "doc", true), output("page", "page", true)], [pull(41)], []);
  const chip = host.querySelector<HTMLElement>("[data-desk-views]")!;
  expect([chip.dataset.deskViews, chip.textContent, chip.getAttribute("aria-label"), chip.dataset.deskViewsUnseen]).toEqual(["3", "3 views", "3 views, To look at", "true"]);
  expect(chip.querySelector('[role="img"]')?.getAttribute("aria-label")).toBe("To look at");
  expect(host.querySelector("[data-agent-pr]")?.textContent).toContain("#41");
});

it("floats its list over the conversation, those to look at first and those seen after, each in the order the core lists them (B22, B23)", async () => {
  const host = await render([output("new.md", "doc", false), output("shot.png", "image", true), output("page", "page", false), output("old.md", "doc", true)], [], []);
  // The shelf is one line; the list is drawn outside it, in a layer.
  expect(host.querySelector("[data-desk-views-list]")).toBeNull();
  await openList("[data-desk-views]");
  const list = document.querySelector("[data-desk-views-list]")!;
  expect(host.contains(list)).toBe(false);
  expect(Array.from(list.querySelectorAll("[data-desk-views-group]")).map((group) => group.textContent)).toEqual(["To look at 2", "Seen 2"]);
  expect(rows()).toEqual(["new.md", "page", "shot.png", "old.md"]);
  expect(Array.from(document.querySelectorAll<HTMLElement>("[data-desk-view-unseen]")).map((row) => row.dataset.deskViewRow)).toEqual(["new.md", "page"]);
});

it("names where each View is: a file's folder under its checkout, a page's address (B23)", () => {
  expect(viewWhere(output("a.md", "doc", true, "/repo/docs/lessons/a.md"))).toBe("docs/lessons");
  expect(viewWhere(output("a.md", "doc", true, "/repo/a.md"))).toBeNull();
  expect(viewWhere(output("page", "page", true))).toBe("127.0.0.1:4399/report");
});

it("opens a row's View and closes the list (B25)", async () => {
  const opened: string[] = [];
  await render([output("a.md", "doc", false), output("b.md", "doc", true)], [], opened);
  await openList("[data-desk-views]");
  await act(async () => document.querySelector<HTMLElement>('[data-desk-view-row="b.md"]')!.click());
  expect(opened).toEqual(["b.md"]);
  expect(document.querySelector("[data-desk-views-list]")).toBeNull();
});

it("ends the list with a dim line when older Views were left out (B27)", async () => {
  await render([output("a.md", "doc", true)], [], [], true);
  await openList("[data-desk-views]");
  expect(document.querySelector("[data-desk-views-older]")?.textContent).toBe("Older views are not listed");
});

it("opens one pull request with a press, on its host with ⌘, and several from the PR mark's list (B26)", async () => {
  const opened: string[] = [];
  const one = await render([], [pull(2532)], opened);
  await act(async () => one.querySelector<HTMLElement>("[data-agent-pr]")!.click());
  await act(async () => one.querySelector<HTMLElement>("[data-agent-pr]")!.dispatchEvent(new MouseEvent("click", { bubbles: true, metaKey: true })));
  expect(opened).toEqual([pr(2532), `github ${pr(2532)}`]);
  // Several are the same mark, the worst state's icon and how many are open, listing each worst first.
  const many = await render([], [pull(2537), pull(2536)], opened);
  expect(many.querySelector("[data-agent-pr] [data-pr-counts]")?.textContent).toBe("2");
  await openList("[data-agent-pr]", many);
  await act(async () => document.querySelector<HTMLElement>('[data-pr-list] [data-pr-list-item="2536"]')!.click());
  expect(opened.at(-1)).toBe(pr(2536));
});

it("opens a pull request only a View showed as that View, its number and title read from the core's label", async () => {
  const opened: string[] = [];
  const shown: DeskOutput = { id: "https://github.com/o/r/pull/77", kind: "pr", label: "#77 keep the head", thumb: null, seen: true, pr_state: "merged", device_id: null, checkout: null, path: null, url: "https://github.com/o/r/pull/77" };
  const host = await render([shown], [pull(41)], opened);
  await openList("[data-agent-pr]");
  expect([...document.querySelectorAll("[data-pr-list] [data-pr-list-item]")].map((item) => item.textContent)).toEqual(["#41change 41", "#77keep the head"]);
  await act(async () => document.querySelector<HTMLElement>('[data-pr-list] [data-pr-list-item="77"]')!.click());
  expect(opened).toEqual([shown.id]);
  expect(host.querySelector("[data-agent-pr]")?.getAttribute("aria-label")).not.toContain("undefined");
});

it("has no views chip for a session that opened no View, and draws nothing for one that made nothing (B21)", async () => {
  const pulls = await render([], [pull(1)], []);
  expect(pulls.querySelector("[data-desk-views]")).toBeNull();
  const none = await render([], [], []);
  expect(none.innerHTML).toBe("");
});
