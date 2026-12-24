import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { jobWorking, type DeskJob } from "../../desk";
import { translate as t } from "../../i18n/client";
import { JobLine, jobStateWords } from "./desk-job-card";

// Mission-115 (activity): a job's place for Desk and what its agent does are two facts, and its card says both.
const job = (extra: Partial<DeskJob>): DeskJob => ({
  id: "intent-1", agent_id: "agent-1", pane_id: "w1:p2", title: "파리크라상 교육 자료 구성안", agent_kind: "claude", project: { workspace_id: "w", label: "creator" }, location: { kind: "worktree", label: "desk-parikrasang-plan" },
  state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [],
  outputs_more: false, thread: null, bot: null, ...extra,
});

function expectHint(extra: Partial<DeskJob>, hint: string) {
  const card = renderToStaticMarkup(createElement(JobLine, { job: job(extra) }));
  expect(card).toContain(`title="${hint}"`);
}

describe("a job card's words", () => {
  it("shows both the move to a tab and what the session does there", () => {
    expectHint({ state: "moved_out", now: "Drive에서 파일 찾는 중" }, `${t("desk.job.moved_out")} · Drive에서 파일 찾는 중`);
    expectHint({ state: "moved_out", activity: "asking", ask: "question", question: "확정할까요?" }, `${t("desk.job.moved_out")} · ${t("desk.ask.question")} · 확정할까요?`);
    expectHint({ state: "moved_out", activity: "done", summary: "구성안을 썼어요" }, `${t("desk.job.moved_out")} · ${t("desk.job.done")} · 구성안을 썼어요`);
    expect(jobStateWords(t, job({ state: "moved_out", activity: "working" }))).toBe(`${t("desk.job.moved_out")} · ${t("desk.job.working")}`);
    // With no row left (its tab closed after it moved), the place is all there is to say.
    expectHint({ state: "moved_out", activity: null }, t("desk.job.moved_out"));
  });

  it("says what an open session's agent does, from its row's activity", () => {
    expectHint({ now: "캡처 중" }, "캡처 중");
    expectHint({ activity: "asking", ask: "approval", question: "rm -rf dist" }, `${t("desk.ask.approval")} · rm -rf dist`);
    expectHint({ activity: "sleeping" }, t("desk.job.sleeping"));
    // With no row to say it (its device not connected), an open job says nothing of its agent and is not counted at work.
    expectHint({ activity: null }, "");
    expect(jobWorking(job({ activity: null }))).toBe(false);
    expectHint({ activity: null, disconnected: true, now: "12분 전까지의 기록" }, `${t("desk.job.disconnected")} · 12분 전까지의 기록`);
  });

  // Thread #77 (2026-12-10): a session its parent ended once its work was done read 실패 in the thread's list while its
  // head said 끝남; an ended session says the word its head says, in no failure's colour.
  it("says an ended session ended, as its head does, and never failed", () => {
    expect(jobStateWords(t, job({ state: "ended", activity: null }))).toBe(t("desk.job.done"));
    expectHint({ state: "ended", activity: null }, t("desk.job.done"));
  });
});
