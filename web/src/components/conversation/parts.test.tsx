// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { threadLines, type AcpSessionUpdate } from "../../desk";
import { LetterTag } from "../letter-mark";
import { QuestionLineView } from "./question-line";
import { SessionEndLine } from "./session-end-line";
import { CompactionLine } from "./compaction-line";
import { conversationTurns, type BackgroundLine, type Notice, type QuestionLine, type ToolRun } from "./rows";
import { HideNotices } from "./hide-notice";
import { BackgroundEndLine, ToolRunLine } from "./tool-lines";

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(node));
  return host;
}

/** The one run a turn of these calls folds into. */
function runOf(updates: AcpSessionUpdate[]): ToolRun {
  const item = conversationTurns(threadLines(updates))[0]!.items.find((one) => one.kind === "run");
  if (item?.kind !== "run") throw new Error("no run");
  return item.run;
}

const command = (id: string, status: "completed" | "failed"): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, title: "ls", kind: "execute", status, rawInput: { command: "ls" } });

it("says a run's counts in one quiet line, a failure alone in red, and opens or folds it when pressed", async () => {
  const run = runOf([command("c1", "completed"), command("c2", "failed"), { sessionUpdate: "tool_call", toolCallId: "e", title: "Write a.md", kind: "edit", status: "completed", content: [{ type: "diff", path: "a.md", oldText: "a", newText: "a\nb" }] }]);
  const toggle = vi.fn();
  const host = await render(<ToolRunLine run={run} open={false} onToggle={toggle} />);
  const line = host.querySelector<HTMLElement>("[data-conversation-run]")!;
  expect(line.textContent).toBe("Ran 2 commands · 1 failed · Changed 1 file+1");
  expect(line.getAttribute("aria-expanded")).toBe("false");
  expect(host.querySelector("[data-tool-failed]")?.className).toContain("text-destructive");
  // No mark leads it: the run is one quiet line (frame fXcC-a1HGH ②).
  expect(host.querySelector("[data-tool-mark]")).toBeNull();
  await act(async () => line.click());
  expect(toggle).toHaveBeenCalledTimes(1);
});

it("says how long the agent thought in the bare thought's place, and how many earlier lines a cap left out, when the screen knows them", async () => {
  const run = runOf([{ sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "plan" } }, command("c1", "completed")]);
  const plain = await render(<ToolRunLine run={run} open={false} onToggle={vi.fn()} />);
  expect(plain.querySelector("[data-conversation-run]")?.textContent).toBe("Thought · Ran 1 command");
  const timed = await render(<ToolRunLine run={run} open={false} onToggle={vi.fn()} thoughtMs={100_000} cut={3} />);
  const line = timed.querySelector("[data-conversation-run]")!;
  expect(line.textContent).toMatch(/^Thought 1\s?m\S* · Ran 1 command · 3 earlier left out$/);
  expect(timed.querySelector("[data-tool-cut]")?.getAttribute("data-tool-cut")).toBe("3");
});

it("draws a run that cannot open, as the phone draws it, as its words alone with no button or chevron", async () => {
  const run = runOf([command("c1", "completed"), command("c2", "failed")]);
  const host = await render(<ToolRunLine run={run} open={false} />);
  const line = host.querySelector<HTMLElement>("[data-conversation-run]")!;
  expect(line.getAttribute("data-conversation-run")).toBe("still");
  expect(line.textContent).toBe("Ran 2 commands · 1 failed");
  expect(host.querySelector("button")).toBeNull();
  expect(host.querySelectorAll("svg")).toHaveLength(0);
});

it("draws each question with its answer under it, or that it waits while asked and was not answered once it ended", async () => {
  const line = (status: QuestionLine["status"], answer: string | null): QuestionLine => ({ kind: "question", id: "q", at: "uq", status, questions: [{ text: "어느 폴더에 둘까요?", choices: ["새 폴더", "기존 폴더"], answer }] });
  const answer = async (status: QuestionLine["status"], given: string | null) => (await render(<QuestionLineView line={line(status, given)} />)).querySelector("[data-question-answer]")?.textContent;
  expect(await answer("completed", "새 폴더")).toBe("새 폴더");
  expect(await answer("pending", null)).toBe("Waiting for an answer");
  expect(await answer("completed", null)).toBe("Not answered");
});

const background = (end: BackgroundLine["end"], extra: Partial<BackgroundLine> = {}): BackgroundLine => ({ kind: "background", id: "bg:t1", at: "u3", end, command: null, durationMs: null, output: null, cut: false, ...extra });

it("says where a background command ended in one gray line, a failure's word alone in red, and opens to its command and exit code", async () => {
  const toggle = vi.fn();
  const line = background({ kind: "command", result: "failed", exit_code: 1, description: "Build the candidate", call: "c1" }, { command: "pnpm build\npnpm test", durationMs: 121_000 });
  const folded = await render(<BackgroundEndLine line={line} open={false} onToggle={toggle} />);
  const head = folded.querySelector<HTMLElement>("[data-conversation-background-line]")!;
  expect(head.textContent).toBe("Background command failed· Build the candidate· 2m 1s");
  expect(folded.querySelector("[data-background-result]")?.className).toContain("text-destructive");
  expect(folded.querySelector("[data-background-mark]")?.getAttribute("data-background-mark")).toBe("command");
  expect(head.getAttribute("aria-expanded")).toBe("false");
  await act(async () => head.click());
  expect(toggle).toHaveBeenCalledTimes(1);
  const opened = await render(<BackgroundEndLine line={line} open onToggle={toggle} />);
  expect(opened.querySelector("[data-background-body]")?.textContent).toBe("pnpm buildExit code 1");
});

it("says a subagent's end with its tool calls and opens to what it handed back; a stopped end is quiet", async () => {
  const line = background({ kind: "subagent", result: "ended", description: "Review", tool_uses: 53 }, { durationMs: 616_000, output: "No blocking findings." });
  const host = await render(<BackgroundEndLine line={line} open onToggle={vi.fn()} />);
  expect(host.querySelector("[data-conversation-background-line]")?.textContent).toBe("Subagent ended· Review· 10m 16s · 53 tool calls");
  expect(host.querySelector("[data-background-mark]")?.getAttribute("data-background-mark")).toBe("subagent");
  expect(host.querySelector("[data-background-body]")?.textContent).toBe("No blocking findings.");
  const stopped = await render(<BackgroundEndLine line={background({ kind: "monitor", result: "stopped" })} open={false} onToggle={vi.fn()} />);
  expect(stopped.querySelector("[data-background-result]")?.className).not.toContain("text-destructive");
  // With nothing to open it is no button.
  expect(stopped.querySelector("[data-conversation-background-line]")?.getAttribute("data-conversation-background-line")).toBe("still");
});

it("says under a second for a subagent that ran less than one, and leaves out tool calls when it made none", async () => {
  const host = await render(<BackgroundEndLine line={background({ kind: "subagent", result: "ended", description: "Check arithmetic", tool_uses: 0 }, { durationMs: 412, output: "51" })} open={false} onToggle={vi.fn()} />);
  expect(host.querySelector("[data-conversation-background-line]")?.textContent).toBe("Subagent ended· Check arithmetic· under 1s");
});

it("is the phone's failure line by its kind and result alone, with no chevron", async () => {
  const host = await render(<BackgroundEndLine line={background({ kind: "command", result: "failed" })} open={false} />);
  const line = host.querySelector("[data-conversation-background-line]")!;
  expect(line.getAttribute("data-conversation-background-line")).toBe("still");
  expect(line.textContent).toBe("Background command failed");
});

// The screen's chip stands for the session's name when it hands one in. Only a program that ended is red; a turn cut
// short, by the operator's stop or an error, is a grey dot of a session that lives on (operator 2026-12-05).
it("draws a session's end as its mark, the session, how it ended and when, red only for a program that ended", async () => {
  const session = { name: "fix-login", mark: null, agent_kind: null, pane_id: "w1:p2" };
  const host = await render(
    <>
      <SessionEndLine end={{ session, stopped: false, reason: null, atMs: Date.UTC(2026, 11, 3, 12, 27) }} />
      <SessionEndLine end={{ session, stopped: true, reason: "interrupted", atMs: null }} />
      <SessionEndLine end={{ session, stopped: true, reason: "error", atMs: null }} name={<b>deploy</b>} />
      <SessionEndLine end={{ session, stopped: true, reason: "exited", atMs: null }} />
    </>,
  );
  const lines = Array.from(host.querySelectorAll<HTMLElement>("[data-conversation-end]"));
  expect(lines.map((line) => line.dataset.conversationEnd)).toEqual(["done", "cut", "cut", "exited"]);
  expect(lines[0]?.textContent).toMatch(/^✓fix-loginEnded · \d\d:\d\d$/);
  // The operator's stop reads as a turn's end line says it (operator 2026-12-06).
  expect(lines[1]?.textContent).toBe("•fix-loginInterrupted");
  expect(lines[2]?.textContent).toBe("•deployTurn cut off · error");
  expect(lines[3]?.textContent).toBe("■fix-loginExited");
  const tones = lines.map((line) => line.querySelector("[aria-hidden].text-center")?.className ?? "");
  expect(tones.map((tone) => tone.includes("text-destructive"))).toEqual([false, false, false, true]);
  expect(tones[1]).toContain("text-muted-foreground");
});

// Every letter line draws the other session after its direction's arrow (operator 2026-12-04), the session record's
// line too; a run of letters names no single session and has none.
it("puts ← before a letter's sender and → before its addressee on the session record's tag, and no arrow on a run", async () => {
  const tag = async (direction?: "sent" | "received") => (await render(<LetterTag who="release-check" label="letter" direction={direction} />)).querySelector("[data-letter-tag]")!.textContent;
  expect(await tag("received")).toBe("←release-check");
  expect(await tag("sent")).toBe("→release-check");
  expect(await tag()).toBe("release-check");
});

// Where the agent compacted: the words alone between two rules, no count, no summary and nothing to press.
it("draws where the agent compacted as one divider that says so and nothing more", async () => {
  const host = await render(<CompactionLine />);
  const line = host.querySelector<HTMLElement>("[data-conversation-compaction]")!;
  expect(line.textContent).toBe("Conversation summarized");
  expect(line.querySelector("button")).toBeNull();
});

// Operator 2026-12-06 (mission-135 hide-notice, Doop frames ⑥ E, ⑦ F and ⑫ K): Hide's own notice is its log line in a
// dashed box, no face, no name head and no envelope; a run of them folds into one line that a press unfolds and folds.
const notice = (key: string, kind: Notice["kind"], first: string, at: number, open = false): Notice => ({ key, kind, first, text: first, at, open });

it("draws one Hide notice as its log line in a dashed box: its kind's dot, Hide and the kind, its line and its time", async () => {
  const toggle = vi.fn();
  const host = await render(<HideNotices notices={[notice("n1", "request", "release-check 기다림 끝", Date.UTC(2026, 11, 6, 9, 57))]} open={false} onToggle={toggle} onToggleRun={vi.fn()} />);
  expect(host.querySelector("[data-notice-box]")?.className).toContain("border-dashed");
  const line = host.querySelector<HTMLElement>("[data-conversation-notice]")!;
  expect(line.querySelector("[data-notice-dot]")?.className).toContain("bg-warning");
  expect(line.querySelector("[data-notice-from]")?.textContent).toBe("Hide Request");
  expect(line.querySelector('[data-notice-text="line"]')?.className).toContain("truncate");
  expect(line.querySelector("time")).not.toBeNull();
  expect(host.querySelector("[data-bot-face], [data-letter-tag], [data-rail-mark], [data-desk-message-head]")).toBeNull();
  await act(async () => line.querySelector("button")!.click());
  expect(toggle).toHaveBeenCalledExactlyOnceWith("n1");
  // Pressed, the whole text stands in place, wrapped and selectable.
  const opened = await render(<HideNotices notices={[{ ...notice("n1", "progress", "PR 4120 is in main", 0, true), text: "PR 4120 is in main\n둘째 줄" }]} open={false} onToggle={vi.fn()} onToggleRun={vi.fn()} />);
  expect(opened.querySelector('[data-notice-text="whole"]')?.textContent).toBe("PR 4120 is in main\n둘째 줄");
  expect(opened.querySelector("[data-notice-dot]")?.className).toContain("bg-status-working");
});

it("folds a run of Hide notices into one line with their count, their lines and their time span, and unfolds it into theirs", async () => {
  const at = Date.UTC(2026, 11, 6, 9, 56);
  const run = [notice("n2", "progress", "PR 4121 is in main", at), notice("n3", "request", "release-check 기다림 끝", at + 60_000), notice("n4", "report", "CI passed", at + 120_000)];
  const toggleRun = vi.fn();
  const folded = await render(<HideNotices notices={run} open={false} onToggle={vi.fn()} onToggleRun={toggleRun} />);
  const head = folded.querySelector<HTMLElement>("[data-notices-head]")!;
  expect(head.querySelector("[data-notice-from]")?.textContent).toBe("3 Hide notices");
  expect(head.querySelector("[data-notices-texts]")?.textContent).toBe("PR 4121 is in main · release-check 기다림 끝 · CI passed");
  expect(head.querySelector("[data-notice-span]")?.textContent).toMatch(/^\S+–\S+$/);
  expect(folded.querySelectorAll("[data-conversation-notice]")).toHaveLength(0);
  expect(head.querySelector("button")?.getAttribute("aria-expanded")).toBe("false");
  await act(async () => head.querySelector("button")!.click());
  expect(toggleRun).toHaveBeenCalledTimes(1);
  // Unfolded, each notice is its own line under the head, in the same one box.
  const unfolded = await render(<HideNotices notices={run} open onToggle={vi.fn()} onToggleRun={vi.fn()} />);
  expect(unfolded.querySelectorAll("[data-notice-box]")).toHaveLength(1);
  expect(Array.from(unfolded.querySelectorAll<HTMLElement>("[data-conversation-notice]"), (line) => line.dataset.conversationNotice)).toEqual(["progress", "request", "report"]);
  expect(unfolded.querySelector("[data-notices-head] button")?.getAttribute("aria-expanded")).toBe("true");
});
