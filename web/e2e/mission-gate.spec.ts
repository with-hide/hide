// The operator's review gate from plan to phone answer (mission-human-gate
// B1, B2, B5, B6, B9, B13, B23): real pane commands, the core's gate arrival
// and its phone projection must agree. Component tests cannot observe that
// command/socket boundary or an answer reaching the same core from the phone.
import fs from "node:fs";
import path from "node:path";
import { expect, test, type BrowserContext, type Locator, type Page } from "@playwright/test";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { pairPhone } from "./phone-pair";
import { enterWorkspace, screenshot } from "./wire";
import { withControl } from "./daemon-actions";
import type { HideAnswer } from "./agent-pane";

type Hide = (args: string[]) => Promise<HideAnswer>;
async function mission(hide: Hide, args: string[]) {
  const { out } = await hide(["mission", ...args]);
  const answer = JSON.parse(out.trim().split("\n").at(-1)!);
  expect(answer.ok, out).toBe(true);
  return answer;
}

// The two registered stand-ins, daemon and paired browser each need to finish
// their real startup; all waits below name observable state, not elapsed time.
test.describe.configure({ timeout: 120_000 }); // wait-ok: two registered stand-ins, daemon startup and a paired phone answer reaching the same core

test("a planned review stays quiet until arrival and the phone's answer passes the desktop gate", async ({ page, browser }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let phoneContext: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "mission-gate", undefined, relay.env);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const conductor = fixture.runAs(fixture.panes[0]);
    // Observe the catalog's readiness before issuing the single create.
    await withControl(daemon, async (control) => {
      await control.until((rest) => rest.git_worktrees_loading === false, "the project catalog read");
    });
    await mission(conductor, ["create", "--title", "화면 검토"]);
    await mission(conductor, ["plan", "--json", JSON.stringify({ scope: "pr", nodes: [
      { key: "screen", title: "화면 확인", kind: "research", criteria: ["화면이 준비됨"], gate: "계획과 결과 화면" },
    ] })]);
    await page.locator("[data-pane-mission-chip]").click();
    const map = page.locator('[data-card="mission"]');
    await expect(map.locator("[data-mission-gates]")).toHaveAttribute("data-mission-gates", "1");
    await expect(map.locator("[data-mission-gate-when]")).toHaveText("before each step's review and CI");
    await expect(map.locator('[data-node-gate="ahead"]')).toHaveText("계획과 결과 화면");
    await expect(map.locator("[data-node-gate-tag]")).toHaveCount(0);
    await screenshot(page, "mission-gate-plan-desktop");
    const paired = await pairPhone(browser, daemon, relay);
    phoneContext = paired.context;
    const phone = paired.phone;
    await phone.locator('[data-phone-tab="missions"]').tap();
    await expect(phone.locator("[data-mission-row-gates]")).toHaveAttribute("data-mission-row-gates", "1");
    await phone.locator("[data-phone-mission]").tap();
    // A plan that asks nothing yet opens on its map; where the operator will look is listed over its steps.
    await phone.locator('[data-phone-mission-map-toggle="map"]').tap();
    await expect(phone.locator("[data-mission-gates]")).toHaveAttribute("data-mission-gates", "1");
    await screenshot(phone, "mission-gate-plan-phone");
    // The Conductor starts only after the operator's conversational approval.
    await mission(conductor, ["start"]);
    await mission(conductor, ["node", "screen", "--status", "working"]);
    await expect(map.locator("[data-node-gate]")).toHaveAttribute("data-node-gate", "ahead");
    await mission(conductor, ["record", "screen", "c1", "--pass", "--evidence", "screen ready"]);
    await expect(map.locator('[data-node-gate="open"]')).toHaveText("계획과 결과 화면");
    await expect(map.locator('[data-node-gate-tag="open"]')).toHaveText("Needs you");
    const decision = map.locator('[data-mission-banner="decision"]');
    await expect(decision).toContainText("Check 계획과 결과 화면 and tell me");
    await map.locator('[data-mission-node="screen"]').click();
    await expect(map.locator("[data-panel-gate]")).toHaveCount(0);
    await expect(phone.locator('[data-phone-step="screen"][data-phone-step-turn]')).toBeVisible();
    await screenshot(page, "mission-gate-open-desktop");
    await screenshot(phone, "mission-gate-open-phone");
    await phone.locator('[data-phone-option="1"]').tap();
    await phone.locator("[data-phone-choice-send]").tap();
    await expect(map.locator('[data-node-gate="passed"]')).toHaveText("계획과 결과 화면");
    await expect(map.locator('[data-panel-gate-via="phone"]')).toContainText("Go on");
    // The map keeps the completed step visible, including when the last
    // research line closes the mission (UI_BEHAVIOR.md, The phone app).
    await phone.locator('[data-phone-mission-map-toggle="steps"]').tap();
    await expect(phone.locator('[data-mission-node="screen"][data-node-look="done"]')).toBeVisible();
    await expect(phone.locator('[data-mission-node="screen"]')).toHaveAttribute("aria-label", /계획과 결과 화면 · (Looked at|확인함)/);
    await screenshot(page, "mission-gate-passed-desktop");
    await screenshot(phone, "mission-gate-passed-phone");
  } finally {
    await phoneContext?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

/** A card's 👤 pin: its gate's state and how many cells of the steps bar stand before it. */
async function pinOf(card: Locator): Promise<[string | null, number] | null> {
  return card.evaluate((el) => {
    const pin = el.querySelector<HTMLElement>("[data-step-pin]");
    return pin ? [pin.dataset.stepPin ?? null, Array.from(pin.parentElement!.children).indexOf(pin)] : null;
  });
}

/** Each card's pin, read again until it stands as expected. */
async function expectPins(map: Locator, pins: Record<string, [string, number]>) {
  for (const [key, expected] of Object.entries(pins)) {
    await expect.poll(() => pinOf(map.locator(`[data-mission-node="${key}"]`)), { message: key }).toEqual(expected);
  }
}

/** The phone's small card draws no steps bar: its accessible name says where the gate stands and how. */
async function expectPhoneGate(phone: Page, key: string, words: RegExp) {
  await expect(phone.locator(`[data-mission-node="${key}"]`)).toHaveAttribute("aria-label", words);
}

test("a gate's pin stands after the step the plan names and stays there when the worker puts its own plan up, on the desktop and the phone", async ({ page, browser }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let phoneContext: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "mission-gate-pin", undefined, relay.env);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const conductor = fixture.runAs(fixture.panes[0]);
    await withControl(daemon, async (control) => {
      await control.until((rest) => rest.git_worktrees_loading === false, "the project catalog read");
    });
    await mission(conductor, ["create", "--title", "카드 핀"]);
    // A gate naming the second step, an end gate naming none, and a start gate.
    await mission(conductor, ["plan", "--inline", JSON.stringify({ scope: "pr", nodes: [
      { key: "screen", title: "카드 핀 화면", kind: "research", criteria: ["핀이 보인다"], steps: ["핀 그리기", "캡처", "보고"], gate: { look: "카드의 핀", after: 2 } },
      { key: "docs", title: "문서", kind: "research", criteria: ["문서가 정리됨"], steps: ["읽기", "쓰기"], gate: "문서 문장" },
      { key: "ship", title: "배포", kind: "research", criteria: ["올라감"], depends_on: ["screen"], steps: ["올리기", "확인"], gate: { look: "배포해도 될지", when: "start" } },
    ] })]);
    await page.locator("[data-pane-mission-chip]").click();
    const map = page.locator('[data-card="mission"]');
    const planned = { screen: ["ahead", 2], docs: ["ahead", 2], ship: ["ahead", 0] } satisfies Record<string, [string, number]>;
    await expectPins(map, planned);
    await expect(map.locator('[data-mission-node="screen"]')).toHaveAttribute("aria-label", /2단계 뒤 확인|Check after step 2/);
    await screenshot(page, "mission-gate-pin-plan-desktop");
    const paired = await pairPhone(browser, daemon, relay);
    phoneContext = paired.context;
    const phone = paired.phone;
    await phone.locator('[data-phone-tab="missions"]').tap();
    await phone.locator("[data-phone-mission]").tap();
    await expectPhoneGate(phone, "screen", /카드의 핀 · (2단계 뒤 확인|Check after step 2)$/);
    await expectPhoneGate(phone, "ship", /배포해도 될지 · (시작 전 확인|Check before the first step)$/);
    await screenshot(phone, "mission-gate-pin-plan-phone");

    // The worker puts its own plan up, its second step dropped: the bar is the worker's, and the pin stays right after the
    // place's second step, which is no cell now, so after the first cell.
    await mission(conductor, ["start"]);
    const worker = fixture.panes[1];
    const listed = JSON.parse((await conductor(["agent", "list"])).out.trim().split("\n").at(-1)!) as { value: { items: { id: string; pane: string }[] } };
    const workerId = listed.value.items.find((agent) => agent.pane === worker)!.id;
    await mission(conductor, ["node", "screen", "--status", "working", "--agent-id", workerId]);
    const file = path.join(fixture.root, "screen-plan.json");
    fs.writeFileSync(file, JSON.stringify({ nodes: [
      { key: "draw", title: "핀 그리기", depends_on: [], status: "done" },
      { key: "old", title: "옛 방식", depends_on: [], status: "dropped" },
      { key: "shoot", title: "캡처", depends_on: ["draw"], status: "working" },
      { key: "report", title: "보고", depends_on: ["shoot"], status: "planned" },
    ] }));
    const plan = await fixture.runAs(worker)(["task", "set", "--file", file]);
    expect(plan.status, plan.out).toBe(0);
    await expect(map.locator('[data-mission-node="screen"] [data-node-steps]')).toHaveAttribute("data-node-steps", "worker");
    await expectPins(map, { screen: ["ahead", 1] });
    await expectPhoneGate(phone, "screen", /카드의 핀 · (1단계 뒤 확인|Check after step 1)$/);
    await screenshot(page, "mission-gate-pin-worker-desktop");
    await screenshot(phone, "mission-gate-pin-worker-phone");

    // Reached, the pin turns the operator's turn; passed from the phone, a check.
    await mission(fixture.runAs(worker), ["record", "screen", "c1", "--pass", "--evidence", "핀이 보임"]);
    await expectPins(map, { screen: ["open", 1] });
    await expectPhoneGate(phone, "screen", /(1단계 뒤 확인 · 내 차례|Check after step 1 · Needs you)$/);
    await screenshot(page, "mission-gate-pin-open-desktop");
    await screenshot(phone, "mission-gate-pin-open-phone");
    // The map's one line about what is asked goes to the list, where it is answered.
    await phone.locator("[data-phone-mission-ask]").tap();
    await phone.locator('[data-phone-option="1"]').tap();
    await phone.locator("[data-phone-choice-send]").tap();
    await expectPins(map, { screen: ["passed", 1] });
    await phone.locator('[data-phone-mission-map-toggle="steps"]').tap();
    await expectPhoneGate(phone, "screen", /1단계 뒤 확인 · 확인함|Check after step 1 · Looked at/);
    await screenshot(page, "mission-gate-pin-passed-desktop");
    await screenshot(phone, "mission-gate-pin-passed-phone");
  } finally {
    await phoneContext?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});
