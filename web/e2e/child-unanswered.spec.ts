// A parent that rests without answering its delegated child's question, on a
// real isolated engine and daemon (mission-142): the child stopped on a
// question, the parent stopped on one of its own, so the parent's row stands
// in 내 차례, and its line says whose question stayed unanswered and what the
// operator does, never the parent's own remaining work.
import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, sendKeys, showTabOf, viewPane, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { sessionIn, setAgentAsking, setAgentState } from "./fixture-agents";
import { startHided, type Daemon } from "./hided-fixture";
import { claudeProjects, continueFixtureTranscript } from "./pane-fixture";
import { enterWorkspace, screenshot, showTasks } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: starting the isolated engine and hided, the two fixture agents and each one's state to settle, as the sibling specs bound it
test.use({ locale: "ko-KR" });

/** Appends the agent's own question call, left unanswered, to its session's transcript. */
function askNatively(fixture: Parameters<typeof claudeProjects>[0], sessionId: string, question: string): void {
  const record = { type: "assistant", sessionId, timestamp: "2026-10-01T09:01:03Z", message: { role: "assistant", content: [{ type: "tool_use", id: "question-call", name: "AskUserQuestion", input: { questions: [{ question, options: [{ label: "계속" }, { label: "멈춤" }] }] } }] } };
  fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", `${sessionId}.jsonl`), `${JSON.stringify(record)}\n`);
}

test("a parent resting on its own question while its child waits says the child's question stayed unanswered", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "child-unanswered");
    const live = daemon;
    // The fixture's second agent is the first one's delegated child.
    const [parent, child] = fixture.panes;
    const remaining = "검증 2라운드와 병합이 아직 남았습니다";
    const asked = "검증 2라운드 결과를 어떻게 할까요";
    // The child's tab is the one shown, so the parent's turn ends unseen.
    await withControl(live, async (control) => {
      viewPane(control, child);
      await showTabOf(control, child);
    });
    // Each agent writes its question to its current session before it stops, as a real turn does.
    for (const [pane, task, reply] of [[child, "검증 2라운드 결과 확인", asked], [parent, "원격 도구 제거 조율", remaining]] as const) {
      await setAgentState(live, pane, "working");
      const session = await sessionIn(live, pane);
      continueFixtureTranscript(fixture, session, { task, reply, question: true });
      // The child's question is the agent's own native one, an unanswered question call: the state the core's one
      // answer (`operator_wait`) reads, which a label alone does not carry.
      if (pane === child) {
        askNatively(fixture, session, asked);
        // A native question holds its pane blocked, which `setAgentAsking` does not read as a rest: type the rest and wait for the question itself.
        await withControl(live, async (control) => {
          sendKeys(control, pane, "\x1b]0;✳ Claude Code\x07");
          await control.until((rest) => (agentIn(rest, pane)?.demand === "question" && agentIn(rest, pane)?.user_turn?.kind === "question" ? true : undefined), `${pane} asking its native question`, 20_000); // wait-ok: the core reading the child's unanswered question call after its rest
        });
      } else {
        await setAgentAsking(live, pane);
      }
    }

    await page.goto(`${live.origin}/#token=${live.token}`);
    await enterWorkspace(page, "fixture");
    const tasks = await showTasks(page);
    const row = tasks.locator(`[data-task-row="${parent}"]`);
    await expect(row).toHaveAttribute("data-task-state", "needs_you", { timeout: 30_000 }); // wait-ok: the core projecting the unread parent into Needs You once the child's question has landed
    // The line is the core's one subject, worded in the interface language: the child's title, what happened and what to do.
    await expect(row).toContainText("답하지 않고 멈춤 · 검증 2라운드 결과 확인 질문 · 열어서 답하게 하기", { timeout: 30_000 }); // wait-ok: the core laying the child_unanswered wording on the parent's row, which the page then draws
    await expect(row).not.toContainText(remaining);
    await screenshot(page, "child-unanswered-task-row");
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});
