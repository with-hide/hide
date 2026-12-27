// The operator stops a whole mission with one press and goes on (operator
// decision 2026-12-24; docs/ui-behavior/mission-halt.md), in Korean on the
// core's own engine and an isolated hided. Only a real daemon, its panes and
// a page together prove the flow: one press types each agent's own interrupt
// into its pane, the stop outlives the daemon, a letter sent meanwhile rings
// nobody until the operator goes on, and their words are typed into the
// Conductor once. Every other rule of the stop is the runtime tests'
// (`hide-core/src/runtime/tests/mission_halt.rs`).

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { HideAnswer } from "./agent-pane";
import { agentIn, closePane, withControl } from "./daemon-actions";
import { builtHooks, paneInputLog, startFixture } from "./engine-fixture";
import { setAgentState, spawnChild } from "./fixture-agents";
import { FIXTURE_MINUTE_MS, shortMinute, startHided, type Daemon } from "./hided-fixture";
import { claudeProjects, writeFixtureTranscript } from "./pane-fixture";
import { quietFor } from "./wait";
import { enterWorkspace, screenshot } from "./wire";

test.describe.configure({ timeout: 300_000 }); // wait-ok: a real daemon starts twice and four minute passes of it are watched
test.use({ locale: "ko-KR" });

type Answer = { ok: boolean; value?: Record<string, unknown>; error?: { code?: string } };

/** What one `hide` command answered, which every one here is expected to do. */
async function ok(hide: (args: string[]) => Promise<HideAnswer>, args: string[]): Promise<Record<string, unknown>> {
  const line = (await hide(args)).out.trim().split("\n").at(-1) ?? "";
  const answer = JSON.parse(line) as Answer;
  expect(answer.ok, `${args.join(" ")}: ${line}`).toBe(true);
  return answer.value ?? {};
}

test("one press rests the Conductor and its worker through a restart, a letter waits for the operator to go on, and their words reach the Conductor once", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "mission-halt", undefined, shortMinute(fixture));
    const [lead, beside] = fixture.panes;
    await withControl(daemon, (control) => closePane(control, beside));
    const conductor = fixture.runAs(lead);
    const repo = fs.realpathSync(path.join(fixture.root, "fixture"));
    const session = `worker-session-${process.pid}`;
    writeFixtureTranscript(claudeProjects(fixture), session, { task: "Token table worker", at: Date.now() });
    const pane = await spawnChild(fixture, daemon, lead, { name: "worker", repo, branch: "worker-task", session });
    const listed = (await ok(conductor, ["agent", "list"])) as { items: { id: string; pane: string }[] };
    const worker = listed.items.find((agent) => agent.pane === pane)!.id;

    const leadSession = await withControl(daemon, (control) => control.until((rest) => agentIn(rest, lead)?.session_id ?? undefined, "the Conductor's session", 20_000));

    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await expect.poll(async () => (await conductor(["mission", "create", "--title", "이메일 링크 로그인"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core answers once it has read this machine's projects
    await ok(conductor, ["mission", "plan", "--json", JSON.stringify({ scope: "pr", nodes: [
      { key: "table", title: "로그인 토큰 테이블", kind: "change", delivery: "pr", criteria: ["테이블이 생겼다"] },
      { key: "screen", title: "로그인 화면", kind: "change", delivery: "pr", criteria: ["화면이 열린다"], depends_on: ["table"] },
    ] })]);
    await ok(conductor, ["mission", "start"]);
    await ok(conductor, ["mission", "node", "table", "--status", "working", "--agent-id", worker, "--line", "마이그레이션 쓰는 중"]);
    await page.locator("[data-pane-mission-chip]").click();
    const map = page.locator('[data-card="mission"]');
    const head = map.locator("[data-mission-summary]");
    const cells = head.locator("[data-progress-cells]");
    await setAgentState(daemon, lead, "working");
    await setAgentState(daemon, pane, "working");
    await expect(cells).toHaveAttribute("data-progress-cells", /working/);
    await screenshot(page, "mission-halt-running");

    /** What was typed into a pane since `from`. */
    const input = (one: string) => (fs.existsSync(paneInputLog(fixture.root, one)) ? fs.readFileSync(paneInputLog(fixture.root, one)) : Buffer.alloc(0));
    const typed = (one: string, from = 0) => input(one).subarray(from).toString("utf8");
    const length = (one: string) => input(one).length;
    const before = { lead: length(lead), worker: length(pane) };
    await map.locator("[data-mission-halt-stop]").click();
    await expect(head.locator('[data-mission-pill="halted"]')).toHaveText("멈춤");
    // Its agent's own interrupt, and nothing else, was typed into each pane.
    await expect.poll(() => [typed(lead, before.lead), typed(pane, before.worker)], { timeout: 20_000 }).toEqual(["\x1b", "\x1b"]); // wait-ok: the interrupt reaches both panes, each on its own worker
    // The stand-ins rest as an interrupted agent does, the worker first, since the Conductor waits on it.
    await setAgentState(daemon, pane, "idle");
    await setAgentState(daemon, lead, "idle");
    await expect(cells).toHaveAttribute("data-progress-cells", "stopped waiting", { timeout: 20_000 }); // wait-ok: the core reads both agents at rest
    await expect(map.locator("[data-mission-halt-agent]")).toHaveCount(0);

    /**
     * An agent takes `prompt` and ends the turn it began, as Claude Code reports both through Hide's hooks.
     * `setAgentState` types the state as a person's keys, which Hide keeps as an unsent draft, through a restart too, and types nothing over.
     */
    const turn = async (run: ReturnType<typeof fixture.runAs>, sessionId: string, prompt: string) => {
      const report = { session_id: sessionId, cwd: repo };
      const events = [{ ...report, hook_event_name: "UserPromptSubmit", prompt }, { ...report, hook_event_name: "Stop", stop_hook_active: false }];
      const script = `const { spawnSync } = require("node:child_process");
for (const event of ${JSON.stringify(events)}) {
  const ran = spawnSync(${JSON.stringify(builtHooks())}, ["hook", "--runtime", "claude-code", "--event", event.hook_event_name], { input: JSON.stringify(event) });
  if (ran.status !== 0) process.exit(1);
}`;
      expect((await run(["-e", script], { program: process.execPath, hook: true })).status).toBe(0);
    };
    // The operator may type to a stopped agent by hand, and it rests again after.
    await turn(fixture.runAs(pane), session, "지금 어디까지 했어?");
    await expect(cells).toHaveAttribute("data-progress-cells", "stopped waiting", { timeout: 20_000 }); // wait-ok: the core reads the worker at rest again

    // A letter to the worker rings nobody, before and after the daemon starts again.
    const letter = (await ok(conductor, ["letter", "send", worker, "--intent", "check", "--kind", "request", "--body", "테이블 이름을 확인해 주세요"])).id as string;
    const letterNow = async () => JSON.stringify(await ok(conductor, ["letter", "show", letter]));
    daemon = await daemon.restart();
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await expect(head.locator('[data-mission-pill="halted"]')).toBeVisible({ timeout: 30_000 }); // wait-ok: the restarted core publishes the mission it read back
    const rested = length(pane);
    await quietFor(page, 2 * FIXTURE_MINUTE_MS, "a letter's bell and every minute pass would ring or wake within this, as the control below does");
    expect(typed(pane, rested)).toBe("");
    expect(await letterNow()).toContain('"state":"pending"');
    await screenshot(page, "mission-halt-stopped");

    // Control: with nothing written everyone goes on, and the same letter rings the worker.
    await map.locator("[data-mission-halt-go-on]").click();
    await expect(head.locator('[data-mission-pill="halted"]')).toHaveCount(0);
    await expect.poll(() => typed(pane, rested), { message: "the held letter rings once the mission goes on", timeout: 60_000 }).not.toBe(""); // wait-ok: the held letter's bell, or the line to go on, in the worker's pane

    await turn(conductor, leadSession, "끊겼던 일을 이어서 하세요.");

    // Stopped again, the operator's words go to the Conductor, once.
    await map.locator("[data-mission-halt-stop]").click();
    await expect(map.locator("[data-mission-halt-input]")).toBeFocused();
    const words = "로그인 화면은 내가 할게. 토큰 테이블만 계속해 줘";
    await page.keyboard.type(words);
    await screenshot(page, "mission-halt-words");
    await page.keyboard.press("Enter");
    await expect.poll(() => typed(lead).split(words).length - 1, { message: "the words typed into the Conductor's pane", timeout: 60_000 }).toBe(1); // wait-ok: the words in the Conductor's pane once its input is free
    await screenshot(page, "mission-halt-told");
    await quietFor(page, 2 * FIXTURE_MINUTE_MS, "a second delivery would be typed at the next minute pass");
    expect(typed(lead).split(words).length - 1).toBe(1);
    // The turn that took them ends with nothing asked, so everyone goes on.
    await turn(conductor, leadSession, typed(lead).split("\n").findLast((line) => line.includes(words))!.replace(/[^[]*(?=\[미션)/, "").trim());
    await expect(map.locator("[data-mission-halt]")).toHaveCount(0, { timeout: 20_000 }); // wait-ok: the core reads the turn's end and lets the rest go on
    await expect(head.locator("[data-mission-pill]")).toHaveText("진행 중");
    await screenshot(page, "mission-halt-went-on");
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});
