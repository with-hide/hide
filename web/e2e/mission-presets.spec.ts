// A mission's general nodes by their presets, from a plan the Conductor writes in its pane to the desktop's map and a
// paired phone (PRD node-presets B1-B3, B5, B10, B12): the preset table, the start gate and the old kind names live in
// the core, and the card only reads them off the snapshot and the phone's frame, drawn on both by the one card
// (`MissionNodeCard`), so this crosses that command/socket boundary as the operator meets it. The card's own drawing of each state is MissionMap.test.tsx's.
import { expect, test, type BrowserContext, type Locator } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { FakeTailscale } from "./fake-tailscale";
import { pairDirectPhone } from "./phone-direct-pair";
import { enterWorkspace, screenshot } from "./wire";
import { chooseCoreLanguage, withControl } from "./daemon-actions";
import type { HideAnswer } from "./agent-pane";

type Hide = (args: string[]) => Promise<HideAnswer>;
type Answer = { ok: boolean; line: string };
/** A satellite's press against its drawn ring, width and height: a touch target (44 px) around a 20 px ring reads 2.2 at whatever scale the map draws. */
async function pressPerRing(mark: Locator): Promise<number[]> {
  const [press, ring] = [await mark.boundingBox(), await mark.locator("[data-node-satellite-face]").boundingBox()];
  return [Math.round((press!.width / ring!.width) * 10) / 10, Math.round((press!.height / ring!.height) * 10) / 10];
}

async function run(hide: Hide, args: string[]): Promise<Answer> {
  const { out } = await hide(["mission", ...args]);
  const line = out.trim().split("\n").at(-1)!;
  return { ok: (JSON.parse(line) as { ok: boolean }).ok, line };
}
async function mission(hide: Hide, args: string[]): Promise<Answer> {
  const answer = await run(hide, args);
  expect(answer.ok, `${args.join(" ")}: ${answer.line}`).toBe(true);
  return answer;
}

const PLAN = {
  scope: "pr",
  nodes: [
    // The kind names from before general nodes still plan, each the general node of that preset (B8).
    { key: "cause", title: "재시도 잠금 원인 찾기", kind: "research", criteria: ["원인을 한 줄로 적는다"] },
    { key: "check", title: "합친 변경 검증", kind: "general", preset: "verify", criteria: ["일곱 항목을 돌린다"] },
    // A worker's model, the Conductor's steps and a reviewer: the card's worker row, steps bar and satellite, on both screens.
    { key: "tidy", title: "사이트 문구 정리", kind: "general", criteria: ["세 곳을 고친다"], worker: { agent: "claude", model: "sonnet" }, steps: ["문구 모으기", "고치기"], checks: [{ as: "review", by: [{ agent: "claude", model: "opus" }] }] },
    // A deploy node asks before it starts, the preset's own gate since the plan names none (B3).
    { key: "ship", title: "1.2.8 배포", kind: "general", preset: "deploy", criteria: ["다운로드가 된다"], depends_on: ["cause"] },
    { key: "wait", title: "로그인 수정 기다림", kind: "external", external: { pr: 77 } },
  ],
};

// The two registered stand-ins, daemon and paired browser each need to finish
// their real startup; all waits below name observable state, not elapsed time.
test.describe.configure({ timeout: 120_000 }); // wait-ok: two registered stand-ins, daemon startup and a paired phone reading the same core

test("general nodes end in their preset's icon and name, a deploy node's start gate asks before it starts, and the phone draws the same (PRD node-presets B1-B3, B5, B10, B12)", async ({ page, browser }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  const tailscale = new FakeTailscale();
  tailscale.install();
  tailscale.ready();
  let daemon: Daemon | null = null;
  let phoneContext: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "mission-presets", undefined, { HIDE_TAILSCALE_BIN: tailscale.bin });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const conductor = fixture.runAs(fixture.panes[0]);
    await withControl(daemon, async (control) => {
      await control.until((rest) => rest.git_worktrees_loading === false, "the project catalog read");
      // The deploy preset's gate is written in the operator's language when the node is planned.
      await chooseCoreLanguage(control, "en");
    });
    await mission(conductor, ["create", "--title", "1.2.8 출시"]);
    await mission(conductor, ["plan", "--json", JSON.stringify(PLAN)]);
    await page.locator("[data-pane-mission-chip]").click();
    const map = page.locator('[data-card="mission"]');
    await expect(map.locator("[data-mission-node]")).toHaveCount(5);
    const foot = (key: string) => map.locator(`[data-mission-node="${key}"] [data-node-foot] [data-node-line="result"]`);
    // Planned, each general node's foot is its preset's icon and name, grey (B1, B5).
    for (const [key, icon, name] of [["cause", "research", "Research"], ["check", "verify", "Verify"], ["tidy", "general", "General"], ["ship", "deploy", "Deploy"]] as const) {
      await expect(foot(key).locator("[data-line-icon]")).toHaveAttribute("data-line-icon", icon);
      await expect(foot(key)).toHaveText(name);
      await expect(foot(key)).toHaveAttribute("data-line-tone", "planned");
    }
    // The deploy node's start gate shows ahead as the faint band, the operator's turn not yet (B3).
    const ship = map.locator('[data-mission-node="ship"]');
    await expect(ship.locator('[data-node-gate="ahead"]')).toHaveText("whether to deploy");
    await expect(ship.locator("[data-node-turn], [data-node-gate-tag]")).toHaveCount(0);
    // The waiting node has no worker: its head's mark is how its wait stands and its line is what it waits for, its pull request
    // in one sentence (B12; option A of the operator's decision on pull request 2848). Without a code host to read, its wait may
    // stand unread, which is still a wait.
    const wait = map.locator('[data-mission-node="wait"]');
    await expect(wait.locator("[data-node-run]")).toHaveCount(0);
    await expect(wait.locator("[data-node-wait-state]")).toHaveAttribute("data-node-wait-state", /^(waiting|unread)$/);
    await expect(wait.locator('[data-node-line="wait"]')).toHaveAttribute("data-wait-kind", "pr");
    await expect(wait.locator("[data-wait-condition]")).toHaveText("if #77 merges");
    await screenshot(page, "mission-presets-plan-desktop");

    await mission(conductor, ["start"]);
    await mission(conductor, ["node", "check", "--status", "working"]);
    await expect(foot("check")).toHaveAttribute("data-line-tone", "working");
    // A finished node shows its result line itself; a verdict shows on any preset, a failed one red with a red mark (B1, B2).
    await mission(conductor, ["record", "cause", "c1", "--pass", "--evidence", "로그 비교"]);
    await mission(conductor, ["node", "cause", "--status", "done", "--line", "재시도 때 잠금이 먼저 풀림"]);
    await expect(foot("cause")).toHaveAttribute("data-line-shows", "line");
    await expect(foot("cause")).toHaveText("재시도 때 잠금이 먼저 풀림");
    await mission(conductor, ["record", "check", "c1", "--pass", "--evidence", "일곱 항목"]);
    await mission(conductor, ["node", "check", "--status", "done", "--verdict", "fail", "--checks", "5/7"]);
    await expect(foot("check")).toHaveText("Failed 5/7");
    await expect(foot("check")).toHaveAttribute("data-line-tone", "failed");
    await expect(map.locator('[data-mission-node="check"] [data-node-mark-failed]')).toBeVisible();
    // Its dependency done, the deploy node asks: the band is the operator's turn, and no worker binds before the pass (B3).
    await expect(ship.locator('[data-node-gate="open"]')).toHaveText("whether to deploy");
    await expect(ship.locator('[data-node-gate-tag="open"]')).toHaveText("Needs you");
    const early = await run(conductor, ["node", "ship", "--status", "working"]);
    expect([early.ok, early.line.includes("mission_gate_before_start")], early.line).toEqual([false, true]);
    await screenshot(page, "mission-presets-asking-desktop");

    const tidy = map.locator('[data-dependency-node="tidy"]');
    const model = await tidy.locator("[data-node-model]").textContent();
    // The phone reads the same presets, gate, result lines and verdicts from its frame, drawn by the desktop's card (B10).
    const paired = await pairDirectPhone(browser, daemon);
    phoneContext = paired.context;
    const phone = paired.phone;
    await phone.locator('[data-phone-tab="missions"]').tap();
    await phone.locator("[data-phone-mission]").tap();
    // The page opens on its step list (Doop 14); the cards are the map's, behind the head's map button.
    await phone.locator("[data-phone-mission-map-toggle]").tap();
    const phoneFoot = (key: string) => phone.locator(`[data-mission-node="${key}"] [data-node-foot] [data-node-line="result"]`);
    for (const [key, icon, name] of [["tidy", "general", "General"], ["ship", "deploy", "Deploy"]] as const) {
      await expect(phoneFoot(key).locator("[data-line-icon]")).toHaveAttribute("data-line-icon", icon);
      await expect(phoneFoot(key)).toHaveText(name);
    }
    await expect(phoneFoot("cause")).toHaveText("재시도 때 잠금이 먼저 풀림");
    await expect(phoneFoot("check")).toHaveText("Failed 5/7");
    await expect(phone.locator('[data-mission-node="check"] [data-node-mark-failed]')).toBeVisible();
    // The planned worker's model as the desktop names it, marked planned, the Conductor's two steps not started, and the reviewer
    // beside the card, not bound yet so its tap opens nothing.
    const phoneTidy = phone.locator('[data-dependency-node="tidy"]');
    await expect(phoneTidy.locator('[data-node-model="plan"]')).toHaveText(model ?? "");
    await expect(phoneTidy.locator("[data-run-planned]")).toBeVisible();
    await expect(phoneTidy.locator('[data-node-steps="plan"] [data-node-steps-waiting]')).toHaveText("2 planned steps · Not started");
    await expect(phoneTidy.locator("[data-node-satellite]")).toHaveAttribute("data-checker-state", "waiting");
    await expect(phoneTidy.locator('[data-node-satellite="claude"]')).toHaveAttribute("aria-disabled", "true");
    expect(await pressPerRing(phoneTidy.locator('[data-node-satellite="claude"]'))).toEqual([2.2, 2.2]);
    await expect(phone.locator('[data-mission-node="ship"] [data-node-gate="open"]')).toHaveText("whether to deploy");
    const phoneWait = phone.locator('[data-mission-node="wait"]');
    await expect(phoneWait.locator("[data-node-wait-state]")).toHaveAttribute("data-node-wait-state", /^(waiting|unread)$/);
    await expect(phoneWait.locator("[data-wait-condition]")).toHaveText("if #77 merges");
    await screenshot(phone, "mission-presets-asking-phone");
    // A finished step's time is its stamps' on both screens.
    const took = await map.locator('[data-mission-node="check"] [data-node-took="total"]').textContent();
    await expect(phone.locator('[data-mission-node="check"] [data-node-took="total"]')).toHaveText(took ?? "");
    // A worker at the step with its own plan: the bar is its steps' with the one being worked named, and a tap opens its conversation.
    const worker = fixture.panes[1];
    const listed = JSON.parse((await conductor(["agent", "list"])).out.trim().split("\n").at(-1)!) as { value: { items: { id: string; pane: string }[] } };
    const workerId = listed.value.items.find((agent) => agent.pane === worker)!.id;
    await mission(conductor, ["node", "tidy", "--status", "working", "--agent-id", workerId]);
    const file = path.join(fixture.root, "tidy-plan.json");
    fs.writeFileSync(file, JSON.stringify({ nodes: [{ key: "gather", title: "문구 모으기", depends_on: [], status: "working" }, { key: "edit", title: "고치기", depends_on: ["gather"], status: "planned" }] }));
    const plan = await fixture.runAs(worker)(["task", "set", "--file", file]);
    expect(plan.status, plan.out).toBe(0);
    for (const card of [tidy, phoneTidy]) {
      await expect(card.locator('[data-node-steps="worker"] [data-node-steps-now]')).toContainText("문구 모으기");
    }
    await phoneTidy.locator("[data-mission-node]").tap();
    await expect(phone.locator(`[data-phone-detail$="|${worker}"]`)).toBeVisible();
  } finally {
    await phoneContext?.close();
    daemon?.stop();
    fixture.stop();
    tailscale.remove();
  }
});
