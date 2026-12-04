// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { threadLines, type AcpSessionUpdate } from "../../desk";
import { NewSessionLine } from "./new-session-line";
import { onRail, RailEnd, RailLetter, railLinks, RailRun, RAIL_ALONE } from "./rail";
import { conversationTurns, type Letter, type ToolRun } from "./rows";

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

describe("railLinks", () => {
  it("joins the steps that follow one another in one message, and lets words, a new message or anything off the rail break it", () => {
    const step = (joins: boolean) => ({ rail: true, joins });
    const off = (joins: boolean) => ({ rail: false, joins });
    // A message: words, three steps, words, one step; then a new message of two steps.
    const links = railLinks([off(false), step(true), step(true), step(true), off(true), step(true), step(false), step(true)]);
    expect(links).toEqual([
      RAIL_ALONE,
      { above: false, below: true },
      { above: true, below: true },
      { above: true, below: false },
      RAIL_ALONE,
      { above: false, below: false },
      { above: false, below: true },
      { above: true, below: false },
    ]);
  });
});

describe("onRail", () => {
  it("puts a new session and a mission on the rail and keeps a plan and an opened output off it, as they are drawn", () => {
    const part = (kind: string) => onRail({ kind: "part", line: { kind: "hide", id: kind, part: { kind } } } as unknown as Parameters<typeof onRail>[0]);
    expect(["spawn", "mission", "plan", "view"].map(part)).toEqual([true, true, false, false]);
  });
});

/** The one run a turn of these calls folds into. */
function runOf(updates: AcpSessionUpdate[]): ToolRun {
  const item = conversationTurns(threadLines(updates))[0]!.items.find((one) => one.kind === "run");
  if (item?.kind !== "run") throw new Error("no run");
  return item.run;
}

const command = (id: string): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, title: "ls", kind: "execute", status: "completed", rawInput: { command: "ls" } });
const thought: AcpSessionUpdate = { sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "plan" } };

const steps = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLElement>("[data-rail-mark]")).map((step) => [step.dataset.railMark, step.dataset.railLink, step.textContent]);

describe("RailRun", () => {
  it("draws a thought as a dot of its own above the run's counts, the counts alone opening the calls", async () => {
    const toggle = vi.fn();
    const host = await render(<RailRun run={runOf([thought, command("c1"), command("c2")])} open={false} onToggle={toggle} link={{ above: true, below: false }} thoughtMs={7_000} />);
    expect(steps(host)).toEqual([
      ["step", "up down", expect.stringMatching(/^Thought 7\s?s/)],
      ["step", "up", "Ran 2 commands"],
    ]);
    // Only the counts are a button, and it says whether its calls stand open.
    const buttons = host.querySelectorAll<HTMLButtonElement>("button");
    expect(buttons).toHaveLength(1);
    expect(buttons[0]!.getAttribute("aria-expanded")).toBe("false");
    await act(async () => buttons[0]!.click());
    expect(toggle).toHaveBeenCalledTimes(1);
    // The rail's dot is the run's mark: no kind icon leads the counts.
    expect(host.querySelector("[data-tool-mark]")).toBeNull();
  });

  it("draws a run of thoughts alone, or of calls alone, as one step", async () => {
    const thoughts = await render(<RailRun run={runOf([thought])} open={false} onToggle={vi.fn()} link={RAIL_ALONE} />);
    expect(steps(thoughts)).toEqual([["step", "alone", "Thought"]]);
    expect(thoughts.querySelector("button")?.getAttribute("data-conversation-run")).toBe("folded");
    const calls = await render(<RailRun run={runOf([command("c1")])} open onToggle={vi.fn()} link={RAIL_ALONE} />);
    expect(steps(calls)).toEqual([["step", "alone", "Ran 1 command"]]);
    expect(calls.querySelector("button")?.getAttribute("aria-expanded")).toBe("true");
  });
});

const letter: Letter = { key: "l1", direction: "received", peer: { name: "release-check", mark: "going", agent_kind: "claude", pane_id: "w1:p2" }, kind: "report", first: "1.3.1을 다시 빌드해 서명했어요.", text: "1.3.1을 다시 빌드해 서명했어요.\ncodesign 통과", command: null };

describe("RailLetter", () => {
  it("is an envelope with ← its sender, its kind and when it came over its first line, opening the whole letter on a press and leaving the name to open its session", async () => {
    const toggle = vi.fn();
    const visit = vi.fn();
    const at = Date.UTC(2026, 11, 4, 7, 29);
    const host = await render(<RailLetter letter={letter} open={false} onToggle={toggle} link={{ above: true, below: true }} at={at} name={<button type="button" data-name onClick={visit}>release-check</button>} />);
    const node = host.querySelector<HTMLElement>("[data-conversation-letter]")!;
    expect(node.dataset.railMark).toBe("letter");
    expect(node.dataset.conversationLetter).toBe("received");
    expect(node.textContent).toMatch(/^←release-checkReport\d\d:\d\d1\.3\.1을 다시 빌드해 서명했어요\.$/);
    expect(host.querySelector("[data-letter-text]")).toBeNull();
    // The press on the node opens the letter; its accessible name says whose letter it is.
    const press = node.querySelector<HTMLButtonElement>("button[aria-expanded]")!;
    expect(press.getAttribute("aria-label")).toBe("Letter from release-check");
    await act(async () => host.querySelector<HTMLElement>("[data-name]")!.click());
    expect(visit).toHaveBeenCalledTimes(1);
    expect(toggle).not.toHaveBeenCalled();
    await act(async () => press.click());
    expect(toggle).toHaveBeenCalledTimes(1);
    const open = await render(<RailLetter letter={{ ...letter, direction: "sent", kind: null }} open onToggle={toggle} link={RAIL_ALONE} trail="Read" />);
    expect(open.querySelector("[data-letter-text]")?.textContent).toBe("1.3.1을 다시 빌드해 서명했어요.\ncodesign 통과");
    expect(open.querySelector("[data-letter-trail]")?.textContent).toBe("Read");
    expect(open.querySelector("[data-letter-peer]")?.textContent).toBe("release-check");
    expect(open.querySelector("[data-letter-arrow]")?.textContent).toBe("→");
  });

  // Option A of the letters in a conversation (operator 2026-12-04): a sent letter always names whom it went to, and one
  // whose addressee Hide cannot name says so in the word a letter's press already uses, never an empty slot.
  it("names a letter whose other side Hide cannot name as someone, never leaving the slot empty", async () => {
    const host = await render(<RailLetter letter={{ ...letter, direction: "sent", kind: "reply", peer: null }} open={false} onToggle={vi.fn()} link={RAIL_ALONE} />);
    expect(host.querySelector("[data-letter-arrow]")?.textContent).toBe("→");
    expect(host.querySelector("[data-letter-peer]")?.textContent).toBe("someone");
    expect(host.querySelector("[data-conversation-letter]")?.textContent).toBe("→someoneReply1.3.1을 다시 빌드해 서명했어요.");
  });

  it("does not name its sender in its sender's own message", async () => {
    const host = await render(<RailLetter letter={letter} open={false} onToggle={vi.fn()} link={RAIL_ALONE} name={false} />);
    expect(host.querySelector("[data-letter-peer]")).toBeNull();
    expect(host.querySelector("[data-letter-arrow]")).toBeNull();
    expect(host.querySelector("[data-conversation-letter]")?.textContent).toBe("Report1.3.1을 다시 빌드해 서명했어요.");
  });
});

describe("RailEnd", () => {
  const session = { name: "release-check", mark: null, agent_kind: "claude", pane_id: "w1:p2" };

  it("is a green check for a finished session and a red square for a stopped one, with the session, how it ended and when", async () => {
    const host = await render(
      <>
        <RailEnd end={{ session, stopped: false, reason: null, atMs: Date.UTC(2026, 11, 4, 7, 31) }} link={{ above: true, below: false }} />
        <RailEnd end={{ session, stopped: true, reason: "error", atMs: null }} link={RAIL_ALONE} />
        <RailEnd end={{ session, stopped: true, reason: "exited", atMs: null }} link={RAIL_ALONE} name={false} />
      </>,
    );
    const ends = Array.from(host.querySelectorAll<HTMLElement>("[data-conversation-end]"));
    expect(ends.map((end) => [end.dataset.conversationEnd, end.dataset.railMark])).toEqual([["done", "done"], ["stopped", "stopped"], ["exited", "stopped"]]);
    expect(ends[0]?.textContent).toMatch(/^release-checkEnded\d\d:\d\d$/);
    expect(ends[0]?.querySelector("[data-rail-gutter] svg")?.getAttribute("class")).toContain("text-success");
    expect(ends[1]?.textContent).toBe("release-checkStopped · error");
    expect(ends[1]?.querySelector("[data-rail-gutter] span span")?.className).toContain("bg-destructive");
    // In the ended session's own message the node does not name it again.
    expect(ends[2]?.textContent).toBe("Exited");
  });
});

describe("NewSessionLine", () => {
  // Option D of the new-session line (operator 2026-12-04): ＋ on the rail, the label first, then the session, its
  // project and ›, the whole line pressing to the session.
  it("is a ＋ node with New session first, then the session, its project and ›, pressing to the session anywhere on the line", async () => {
    const visit = vi.fn();
    const host = await render(<NewSessionLine name={<b>release-check</b>} label="release-check" project="herdr-ide" onPress={visit} link={{ above: true, below: false }} />);
    const node = host.querySelector<HTMLElement>('[data-desk-hide-part="spawn"]')!;
    expect(node.dataset.railMark).toBe("new");
    expect(node.dataset.railLink).toBe("up");
    expect(node.querySelector("[data-rail-gutter] svg")).not.toBeNull();
    expect(node.querySelector("[data-rail-gutter] [data-agent-mark]")).toBeNull();
    expect(node.textContent).toBe("New sessionrelease-checkherdr-ide");
    expect(node.querySelector("[data-new-session]")?.className).toContain("text-foreground");
    const press = node.querySelector<HTMLButtonElement>('button[aria-label="Open release-check"]')!;
    await act(async () => press.click());
    expect(visit).toHaveBeenCalledTimes(1);
  });

  it("leaves the project out when the screen does not know it, and presses to nothing before the session exists", async () => {
    const host = await render(<NewSessionLine name={<b>release-check</b>} label="release-check" project={null} link={RAIL_ALONE} trail={<span>Queued</span>} />);
    expect(host.querySelector("[data-new-session-project]")).toBeNull();
    expect(host.querySelector("button")).toBeNull();
    expect(host.textContent).toBe("New sessionrelease-checkQueued");
  });
});
