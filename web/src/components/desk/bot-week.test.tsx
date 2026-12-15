// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { BotWeek } from "../../generated/hided-ws";
import { TooltipProvider } from "../ui/tooltip";
import { BotWeekDetail, BotWeekLine } from "./bot-week";

// Expected answers are mission-134 decisions 10-14 and Doop `dneUQ8rc5r`, with the money rule of a project's cost
// (docs/ui-behavior/projects.md B23): a quiet bar before the first reading, `–` while none succeeded, `$0.00` with no
// priced call, `≥` when only part is priced, an unpriced agent named apart, and a dimmed example a bot that has not
// worked cannot press.

const DAYS = ["2026-11-29", "2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04", "2026-12-05"];
const week = (extra: Partial<BotWeek> = {}): BotWeek => ({
  bot: "b1", micro_usd: 18_400_000, tokens: 2_400_000, days: DAYS.map((date, index) => ({ date, micro_usd: index * 1_000_000 })),
  models: [{ agent: "claude", model: "opus", micro_usd: 12_100_000 }], models_more: 0, projects: [{ workspace_id: "w-hide", micro_usd: 11_200_000 }, { workspace_id: null, micro_usd: 800_000 }], projects_more: 0,
  costly: [{ number: 9, title: "먼저 볼 이슈", micro_usd: 6_200_000, unpriced: false }, { number: 4, title: "가격 모를 스레드", micro_usd: 0, unpriced: true }],
  threads: 9, replies: 64, sessions: 23, worked_ms: 6 * 3_600_000 + 12 * 60_000, missions: 2, missions_ended: 1,
  unpriced_agents: [], partial: false, waiting: false, stale: false, limited: false, ...extra,
});

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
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
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
}
const line = () => document.querySelector<HTMLElement>("[data-bot-week]")!;
const total = () => document.querySelector<HTMLElement>("[data-bot-week-total]")?.textContent;

it("shows a quiet bar before the first reading and `–` while no reading succeeded, neither pressed", async () => {
  const open = vi.fn();
  await render(<BotWeekLine read={{ state: "pending" }} onOpen={open} />);
  expect(line().dataset.botWeek).toBe("pending");
  expect(line().textContent).toBe("");
  document.body.innerHTML = "";
  await render(<BotWeekLine read={{ state: "failed" }} onOpen={open} />);
  expect(line().dataset.botWeek).toBe("failed");
  expect(line().textContent).toContain("–");
  expect(document.querySelector("button")).toBeNull();
  expect(open).not.toHaveBeenCalled();
});

it("draws a worked week as one press that opens the detail, `≈` exact and `≥` when only part is priced", async () => {
  const open = vi.fn();
  await render(<BotWeekLine read={{ state: "ready", week: week(), failed: false }} onOpen={open} />);
  expect(total()).toBe("≈ $18.40");
  expect(line().textContent).toContain("Tokens 2.4M · Threads 9");
  await act(async () => line().click());
  expect(open).toHaveBeenCalledTimes(1);
  document.body.innerHTML = "";
  await render(<BotWeekLine read={{ state: "ready", week: week({ partial: true }), failed: false }} onOpen={open} />);
  expect(total()).toBe("≥ $18.40");
  document.body.innerHTML = "";
  // Calls with no price at all: `$0.00`, never a guess.
  await render(<BotWeekLine read={{ state: "ready", week: week({ micro_usd: 0 }), failed: false }} onOpen={open} />);
  expect(total()).toBe("$0.00");
});

it("shows a bot that has not worked its week as a dimmed example it cannot press, saying so", async () => {
  const open = vi.fn();
  for (const read of [{ state: "ready" as const, week: null, failed: false }, { state: "ready" as const, week: week({ sessions: 0, micro_usd: 0 }), failed: false }]) {
    document.body.innerHTML = "";
    await render(<BotWeekLine read={read} onOpen={open} />);
    expect(line().dataset.botWeek).toBe("example");
    expect(document.querySelector("[data-bot-week-preview]")?.getAttribute("aria-hidden")).toBe("true");
    expect(document.querySelector("button")).toBeNull();
    expect(line().textContent).toContain("An example. It fills in once this bot works.");
  }
  expect(open).not.toHaveBeenCalled();
});

it("details the week: figures, by model and by project with 프로젝트 없음, an unpriced agent named apart, the costliest threads opening, and `‹ 개요` back", async () => {
  const thread = vi.fn();
  const back = vi.fn();
  await render(
    <BotWeekDetail
      week={week({ partial: true, unpriced_agents: ["codex"] })}
      failed
      counts={{ automationRuns: 7, automationFailed: 1, cut: false }}
      projectName={(id) => (id === "w-hide" ? "herdr-ide" : null)}
      onThread={thread}
      onBack={back}
    />,
  );
  const detail = document.querySelector<HTMLElement>("[data-bot-week-detail]")!;
  expect(detail.querySelector("[data-desk-glance-crumb]")?.textContent).toContain("Last 7 days");
  expect(detail.textContent).toContain("≥ $18.40");
  expect(detail.textContent).toContain("Some calls had no price, so this is a lower bound");
  expect(detail.textContent).toContain("Showing the last read");
  expect(detail.querySelector("[data-bot-week-unpriced]")?.textContent).toBe("No price: Codex");
  const figures = [...detail.querySelectorAll<HTMLElement>("[data-week-figure]")].map((one) => one.textContent);
  expect(figures).toEqual(["Threads964 replies", "Sessions23Worked 6.2h", "Missions2Ended 1", "Automation runs71 failed"]);
  expect(detail.textContent).toContain("herdr-ide");
  expect(detail.textContent).toContain("No project");
  // A thread whose calls had no price says so rather than `$0.00`.
  expect([...detail.querySelectorAll<HTMLElement>("[data-bot-week-thread]")].map((row) => row.textContent)).toEqual(["#9 먼저 볼 이슈$6.20", "#4 가격 모를 스레드No price"]);
  await act(async () => detail.querySelector<HTMLElement>("[data-bot-week-thread='9']")!.click());
  await act(async () => detail.querySelector<HTMLElement>("[data-desk-glance-back]")!.click());
  expect([thread.mock.calls, back.mock.calls.length]).toEqual([[[9]], 1]);
});

// Inventory Q-33: the lasting conversation's cost counts among the costliest, under the bot's name and no number.
it("names the bot's lasting conversation by the bot alone among the costliest", async () => {
  const talk = 4_503_599_627_370_498;
  await render(<BotWeekDetail week={week({ costly: [{ number: talk, title: "마케팅", micro_usd: 6_200_000, unpriced: false }, { number: 9, title: "먼저 볼 이슈", micro_usd: 1_000_000, unpriced: false }] })} failed={false} counts={{ automationRuns: 0, automationFailed: 0, cut: false }} projectName={() => null} conversation={talk} onThread={vi.fn()} onBack={vi.fn()} />);
  expect([...document.querySelectorAll<HTMLElement>("[data-bot-week-thread]")].map((row) => row.textContent)).toEqual(["마케팅$6.20", "#9 먼저 볼 이슈$1.00"]);
});

// Review round 1, O1 and M6: a run count the window holds only part of reads `50+`; a project Hide no longer lists, and
// whose name the bot's threads did not keep, says it was removed rather than its id; rows past the sixteen named are
// counted under their list.
it("says a cut run count, a removed project and the rows past the named ones", async () => {
  await render(
    <BotWeekDetail
      week={week({ projects: [{ workspace_id: "w-gone", micro_usd: 11_200_000 }], models_more: 3, projects_more: 1 })}
      failed={false}
      counts={{ automationRuns: 50, automationFailed: 2, cut: true }}
      projectName={() => null}
      onThread={vi.fn()}
      onBack={vi.fn()}
    />,
  );
  const figure = document.querySelector<HTMLElement>("[data-week-figure='automations']")!;
  expect(figure.textContent).toBe("Automation runs50+2 failed");
  expect(document.querySelector("[data-cost-amounts='projects']")?.textContent).toContain("Removed project");
  expect(document.querySelector("[data-cost-amounts='projects']")?.textContent).not.toContain("w-gone");
  expect([...document.querySelectorAll<HTMLElement>("[data-cost-amounts-more]")].map((more) => more.textContent)).toEqual(["3 more", "1 more"]);
});
