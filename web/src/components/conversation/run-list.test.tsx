// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { threadLines, type AcpSessionUpdate, type ThreadLine } from "../../desk";
import { runCounts, type ToolLine } from "./rows";
import { RESULT_LINES, RunList, RunTrail } from "./run-list";

// Frame fXcC-a1HGH (operator 2026-12-18): a run is one quiet line; opened, one bordered list of rows of one height; a
// pressed row opens under itself to the whole command, what came out, why it failed and a change's lines.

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

/** A command as a session's reader sends it: the call with the folder it ran in, when its record says it, then its end. */
function command(status: "completed" | "failed", printed: string | null, cwd: string | null, text = "git branch --show-current"): ToolLine {
  const updates: AcpSessionUpdate[] = [
    { sessionUpdate: "tool_call", toolCallId: "c", title: text, kind: "execute", status: "pending", rawInput: { command: text }, _meta: { hide: cwd === null ? {} : { cwd } } },
    { sessionUpdate: "tool_call_update", toolCallId: "c", status, ...(printed === null ? {} : { content: [{ type: "content", content: { type: "text", text: printed } }] }) },
  ];
  const [line] = threadLines(updates);
  if (line?.kind !== "tool") throw new Error("a command reads as a tool line");
  return line;
}

const read: ThreadLine = threadLines([{ sessionUpdate: "tool_call", toolCallId: "r", title: "Read notes.md", kind: "read", status: "completed", locations: [{ path: "notes.md" }] }])[0]!;
const edit: ThreadLine = threadLines([{ sessionUpdate: "tool_call", toolCallId: "e", title: "Write a.ts", kind: "edit", status: "completed", locations: [{ path: "a.ts" }], content: [{ type: "diff", path: "a.ts", oldText: "one\ntwo", newText: "one\nthree" }] }])[0]!;
const thought: ThreadLine = { kind: "thought", id: "t", message: null, text: "어디서 열렸는지 본다\n둘째 줄" };

const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>("[data-run-row]")];
const cells = (row: HTMLElement) => ["kind", "subject"].map((cell) => row.querySelector(`[data-run-row-${cell}]`)?.textContent);
const press = (row: HTMLElement) => act(async () => row.querySelector<HTMLButtonElement>("button[aria-expanded]")!.click());

describe("a run's list", () => {
  it("lists each call as one row: its kind in a word, what it worked on, and its state's dot, with no length its record does not give", async () => {
    const host = await render(<RunList lines={[thought, read, command("completed", "main", null), edit]} thoughtMs={18_000} />);
    expect(host.querySelector("[data-conversation-run-list]")?.className).toContain("border");
    expect(rows(host).map(cells)).toEqual([["Thought", "어디서 열렸는지 본다"], ["Read", "notes.md"], ["Command", "git branch --show-current"], ["Edit", "a.ts"]]);
    // Only the thought says how long it took; a finished call's length is not in its record.
    expect(rows(host).map((row) => row.querySelector("[data-run-row-time]")?.textContent ?? null)).toEqual(["18s", null, null, null]);
    expect(rows(host).slice(1).map((row) => row.querySelector("[data-run-row-dot]")?.getAttribute("data-run-row-dot"))).toEqual(["completed", "completed", "completed"]);
    expect(host.querySelector("[data-run-row-subject]")?.className).not.toContain("font-mono");
    expect(rows(host)[2]!.querySelector("[data-run-row-subject]")?.className).toContain("font-mono");
  });

  it("opens a pressed row under itself to the whole command and what came out, and closes it on the next press", async () => {
    const copy = vi.fn();
    const printed = Array.from({ length: RESULT_LINES + 3 }, (_, at) => `line ${at + 1}`).join("\n");
    const host = await render(<RunList lines={[command("completed", printed, null, "for a in u0 u1; do\n  echo $a\ndone")]} onCopy={copy} />);
    const [row] = rows(host);
    expect(row!.querySelector("[data-run-row-subject]")?.textContent).toBe("for a in u0 u1; do");
    await press(row!);
    const button = row!.querySelector("button[aria-expanded]")!;
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(document.getElementById(button.getAttribute("aria-controls")!)).not.toBeNull();
    const blocks = [...row!.querySelectorAll("pre")].map((pre) => pre.textContent);
    expect(blocks[0]).toBe("for a in u0 u1; do\n  echo $a\ndone");
    expect(blocks[1]!.split("\n")).toHaveLength(RESULT_LINES);
    await act(async () => row!.querySelector<HTMLButtonElement>("[data-run-row-whole]")!.click());
    expect(row!.querySelectorAll("pre")[1]!.textContent!.split("\n")).toHaveLength(RESULT_LINES + 3);
    await act(async () => row!.querySelector<HTMLButtonElement>("[data-run-row-copy]")!.click());
    expect(copy).toHaveBeenCalledWith("for a in u0 u1; do\n  echo $a\ndone");
    await press(row!);
    expect(row!.querySelector("[data-run-row-detail]")).toBeNull();
  });

  it("says why a call failed in red, with the folder it ran in, each only when its record says it (issue 3915)", async () => {
    const host = await render(<RunList lines={[command("failed", "\nfatal: not a git repository\n", "~/hide-bot/rooms/1"), command("failed", null, null)]} />);
    expect(rows(host)[0]!.querySelector("[data-run-row-dot]")?.getAttribute("data-run-row-dot")).toBe("failed");
    await press(rows(host)[0]!);
    const failure = rows(host)[0]!.querySelector("[data-run-row-failure]")!;
    expect(failure.className).toContain("text-destructive");
    expect(failure.textContent).toBe("Failed · fatal: not a git repository · ~/hide-bot/rooms/1");
    await press(rows(host)[1]!);
    expect(rows(host)[1]!.querySelector("[data-run-row-failure]")?.textContent).toBe("Failed");
  });

  it("opens a change to its counts and its lines", async () => {
    const host = await render(<RunList lines={[edit]} />);
    await press(rows(host)[0]!);
    expect(rows(host)[0]!.querySelector("[data-tool-change]")?.getAttribute("data-tool-change")).toBe("1:1");
    expect([...rows(host)[0]!.querySelectorAll("pre span")].map((line) => line.textContent)).toEqual(["  one", "- two", "+ three"]);
  });

  it("draws rows a finger's height on the phone", async () => {
    const host = await render(<RunList lines={[read]} size="phone" />);
    expect(rows(host)[0]!.querySelector("button")?.className).toContain("min-h-(--size-touch-target)");
  });
});

describe("a finished run's line", () => {
  const run = { key: "k", lines: [thought, read], counts: runCounts([thought, read]), mark: "read" as const };
  it("is one quiet line with no dot or rule, opening its list under it", async () => {
    const toggle = vi.fn();
    const folded = await render(<RunTrail run={run} open={false} onToggle={toggle} thoughtMs={18_000} />);
    expect(folded.querySelector("[data-conversation-trail]")?.textContent).toBe("Thought 18s · Read 1 file");
    expect(folded.querySelector("[data-rail-mark]")).toBeNull();
    expect(folded.querySelector("[data-conversation-run-list]")).toBeNull();
    await act(async () => folded.querySelector<HTMLButtonElement>("[data-conversation-run]")!.click());
    expect(toggle).toHaveBeenCalledOnce();
    const open = await render(<RunTrail run={run} open onToggle={toggle} />);
    expect(open.querySelector("[data-conversation-run-list]")).not.toBeNull();
    // With nothing to open it (a session on the phone), it is the line alone.
    const still = await render(<RunTrail run={run} open />);
    expect(still.querySelector("[data-conversation-run-list]")).toBeNull();
    expect(still.querySelector("button")).toBeNull();
  });
});

it("leaves out what a failed call printed when its one line is the reason it already says", async () => {
  const host = await render(<RunList lines={[command("failed", "fatal: not a git repository\n", null), command("failed", "error: one\nerror: two", null)]} initial={0} />);
  expect(rows(host)[0]!.querySelectorAll("pre")).toHaveLength(1);
  await press(rows(host)[1]!);
  expect(rows(host)[1]!.querySelectorAll("pre")).toHaveLength(2);
});
