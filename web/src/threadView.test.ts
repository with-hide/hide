import { describe, expect, it } from "vitest";
import type { AgentRow, Mission, PlanView, SessionThreadHistorySection, SessionThreadSection, ThreadPage } from "./snapshot";
import { hidePart, threadConversation, threadInputHeld, threadScreen } from "./threadView";

const said = (text: string) => ({ sessionUpdate: "agent_message_chunk", content: { type: "text", text } });

function page(texts: string[], parts: ThreadPage["parts"] = {}, sessions: ThreadPage["sessions"] = {}, start = 0): ThreadPage {
  return { record: "r1", start, updates: texts.map(said), parts, sessions };
}

function thread(extra: Partial<SessionThreadSection> = {}): SessionThreadSection {
  return { generation: 2, state: "ready", pane_id: "w1:p1", machine: "mac", failure: null, pane: "same", connected: true, has_older: false, older: "idle", tail: null, input: null, queue: null, choice: {}, newer: "loading", leftover: null, ...extra };
}

describe("a thread's conversation", () => {
  it("is the kept pages, oldest first, then the live page", () => {
    const history: SessionThreadHistorySection = {
      generation: 2,
      pages: [page(["처음"], { a: { kind: "plan" } }), page(["둘째"], { b: { kind: "letter", to: "agent-7", body: "hi", letter_kind: null, reply_to: null } }, { "agent-7": { pane_id: "w1:p2", machine: "mac" } }, 100)],
    };
    const spawned = { kind: "spawn" as const, name: "review", intent: null, agent_id: "agent-42" };
    const shown = threadConversation(thread({ tail: page(["지금"], { b: spawned }, { "agent-42": { pane_id: "w1:p3", machine: "mac" } }, 200) }), history);
    expect(shown.updates.map((update) => (update.content as { text: string }).text)).toEqual(["처음", "둘째", "지금"]);
    expect(shown.parts).toEqual({ a: { kind: "plan" }, b: spawned });
    expect(shown.sessions).toEqual({ "agent-7": { pane_id: "w1:p2", machine: "mac" }, "agent-42": { pane_id: "w1:p3", machine: "mac" } });
  });

  it("names each line by its page's start in the record, so reading a page above, the live page joining the kept ones, or the oldest one let go moves none", () => {
    const user = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text } });
    // Pages that begin alike, as an agent's todo list starts a page with no message id or time of its own.
    const plan = { sessionUpdate: "plan", entries: [{ content: "단계", priority: "medium", status: "pending" }] };
    const older = { record: "r1", start: 0, updates: [plan, user("처음 질문"), said("처음 답")], parts: {}, sessions: {} };
    const kept = { record: "r1", start: 400, updates: [plan, user("둘째 질문"), said("둘째 답")], parts: {}, sessions: {} };
    const live = { record: "r1", start: 900, updates: [plan, user("지금 질문"), said("지금 답")], parts: {}, sessions: {} };
    const ids = (history: ThreadPage[], tail: ThreadPage | null) => {
      const lines = threadScreen(thread({ tail }), { generation: 2, pages: history }, {}, []).lines;
      return new Map(lines.filter((line) => "text" in line).map((line) => [(line as { text: string }).text, line.id]));
    };
    const first = ids([kept], live);
    // The page before is read in above.
    const read = ids([older, kept], live);
    expect(read.get("둘째 답")).toBe(first.get("둘째 답"));
    expect(read.get("지금 답")).toBe(first.get("지금 답"));
    expect(new Set(read.values()).size).toBe(read.size);
    // The live page filled and joined the kept pages, and the oldest was let go.
    const moved = ids([kept, live], null);
    expect(moved.get("둘째 답")).toBe(first.get("둘째 답"));
    expect(moved.get("지금 답")).toBe(first.get("지금 답"));
  });

  it("leaves out the kept pages of a thread that closed", () => {
    const stale: SessionThreadHistorySection = { generation: 1, pages: [page(["다른 스레드"])] };
    expect(threadConversation(thread({ tail: page(["지금"]) }), stale).updates).toHaveLength(1);
    expect(threadConversation(thread({ state: "closed" }), stale).updates).toEqual([]);
    expect(threadConversation(null, null).updates).toEqual([]);
  });
});

describe("the input box", () => {
  it("sends only while the pane runs the thread's session and nothing else is on its way", () => {
    expect(threadInputHeld(thread())).toBeNull();
    expect(threadInputHeld(thread({ pane: "changed" }))).toBe("pane_changed");
    expect(threadInputHeld(thread({ pane: "gone" }))).toBe("pane_gone");
    expect(threadInputHeld(thread({ input: { request_id: "r", state: "sending" } }))).toBe("in_flight");
    expect(threadInputHeld(thread({ input: { request_id: "r", state: "refused", reason: "asleep" } }))).toBeNull();
    expect(threadInputHeld(null)).toBe("closed");
  });
});

describe("a thread's screen", () => {
  const row = (pane_id: string, identity_label: string, mark: AgentRow["mark"]) => ({ pane_id, identity_label, mark, agent_kind: "codex" }) as AgentRow;
  const call = (toolCallId: string, title: string) => ({ sessionUpdate: "tool_call", toolCallId, kind: "execute", title, status: "completed" });
  const plan = { pane_id: "w1:p9" } as PlanView;
  const mission = { id: "mission-3", title: "Desk 1차", status: "running", decision: null, conductor: { present: true }, nodes: [{ key: "done", depends_on: [], status: "done", attention: null }, { key: "working", depends_on: [], status: "working", attention: null }, { key: "dropped", depends_on: [], status: "dropped", attention: null }] } as unknown as Mission;
  const tail: ThreadPage = {
    record: "r1", start: 0,
    updates: [
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "다음 단계\n둘째 줄" }, _meta: { hide: { origin: "letter", from: "lead" } } },
      call("a", "hide request send agent-7 --intent m:ask"),
      call("b", "hide agent spawn --name review"),
      call("p1", "hide task set"),
      call("p2", "hide task node 2 --status done"),
      call("d", "hide diff open notes.md"),
      call("m", "hide mission show --mission mission-3"),
      call("gone", "hide mission show --mission mission-9"),
      call("f", "hide file open shots/dark.png"),
    ],
    parts: {
      a: { kind: "letter", to: "agent-7", body: "봐줘\n자세한 건 아래", letter_kind: null, reply_to: null },
      b: { kind: "spawn", name: "review", intent: null, agent_id: "agent-42" },
      p1: { kind: "plan" },
      p2: { kind: "plan" },
      d: { kind: "view", view: "diff", target: "notes.md", view_id: null },
      m: { kind: "mission", mission: "mission-3" },
      gone: { kind: "mission", mission: "mission-9" },
      f: { kind: "view", view: "file", target: "shots/dark.png", view_id: "v3" },
    },
    sessions: { "agent-7": { pane_id: "w1:p2", machine: "mac" }, lead: { pane_id: "w1:p1", machine: "mac" } },
  };

  it("draws each hide call as the part it made, a named session as its row, and what Hide cannot draw truly as the command", () => {
    const screen = threadScreen(thread({ pane_id: "w1:p9", tail }), null, { plans: { items: [plan] }, missions: { items: [mission] } }, [row("w1:p2", "리뷰어", "going"), row("w1:p1", "리드", "turn")]);
    const drawn = Object.fromEntries(screen.lines.map((line) => [line.id, line.kind === "hide" ? line.part : line.kind]));
    expect(screen.lines[0]).toMatchObject({ kind: "user", origin: "letter", peer: { name: "리드", mark: "turn", agent_kind: "codex", pane_id: "w1:p1" } });
    expect(drawn).toMatchObject({
      // A letter keeps its whole body, which its band opens to, and the kind it was sent as.
      a: { kind: "letter", peer: { name: "리뷰어", mark: "going", pane_id: "w1:p2" }, body: "봐줘\n자세한 건 아래", letterKind: null },
      // agent-42 has no live session: its chip is the name it was given.
      b: { kind: "spawn", session: { name: "review", mark: null, pane_id: null } },
      // Only the last plan call draws the plan as it is now.
      p1: "tool",
      p2: { kind: "plan", plan },
      d: "tool",
      m: { kind: "mission", mission: { id: "mission-3", title: "Desk 1차", status: "running", done: 1, total: 2, turn: null, delay: null } },
      gone: "tool",
      // The View its answer named travels with the line, which is how the session's View is found (`outputNamed`).
      f: { kind: "view", output: { id: "v3", kind: "image", label: "dark.png", thumb: null, seen: true, pr_state: null }, view_id: "v3" },
    });
  });

  it("draws a reply to the session its answer named, and to no one when the core found no answer", () => {
    const replies: ThreadPage = {
      record: "r1", start: 0,
      updates: [call("r1", "hide letter reply letter-9 --intent m:a --body 고쳤어요"), call("r2", "hide letter reply letter-4 --intent m:b --body 봤어요")],
      parts: { r1: { kind: "letter", to: "lead", body: "고쳤어요", letter_kind: "reply", reply_to: "letter-9" }, r2: { kind: "letter", to: null, body: "봤어요", letter_kind: "reply", reply_to: "letter-4" } },
      sessions: { lead: { pane_id: "w1:p1", machine: "mac" } },
    };
    const drawn = Object.fromEntries(threadScreen(thread({ tail: replies }), null, {}, [row("w1:p1", "리드", "turn")]).lines.map((line) => [line.id, line.kind === "hide" ? line.part : line.kind]));
    expect(drawn.r1).toMatchObject({ kind: "letter", letterKind: "reply", peer: { name: "리드", pane_id: "w1:p1" }, body: "고쳤어요" });
    expect(drawn.r2).toMatchObject({ kind: "letter", letterKind: "reply", peer: null, body: "봤어요" });
  });

  it("is being read until the record answers, and says why when it cannot be read", () => {
    expect(threadScreen(thread({ state: "loading" }), null, {}, [])).toMatchObject({ reading: true, failure: null, lines: [] });
    expect(threadScreen(thread({ state: "failed", failure: "no_record" }), null, {}, [])).toMatchObject({ reading: false, failure: "no_record" });
  });
});

describe("an opened page", () => {
  const found = { session: (name: string) => ({ name, mark: null, agent_kind: null, pane_id: null }), plan: null, missions: undefined };
  const opened = (target: string, view_id: string | null = null) => {
    const drawn = hidePart({ kind: "view", view: "browser", target, view_id }, found);
    return drawn?.kind === "view" ? drawn.output : null;
  };

  // `hide browser open <path>` loads the file it names, so the conversation reads the page as that file (with-hide/hide
  // mission-123 conv-marks): a path, its file name, and the View its answer named.
  it("is the file it shows when the call typed a path or a file address", () => {
    expect(opened("agents/runs/m/mockup.html", "v7")).toMatchObject({ id: "v7", kind: "page", label: "mockup.html", path: "agents/runs/m/mockup.html", url: null });
    expect(opened("/work/repo/out/index.html")).toMatchObject({ id: "/work/repo/out/index.html", label: "index.html", path: "/work/repo/out/index.html", url: null });
    expect(opened("file:///work/repo/%EB%B3%B4%EA%B3%A0%EC%84%9C%201.html")).toMatchObject({ label: "보고서 1.html", path: "/work/repo/보고서 1.html", url: null });
    expect(opened("file:///C:/site/index.html")).toMatchObject({ path: "C:/site/index.html", url: null });
    expect(opened("C:\\site\\index.html")).toMatchObject({ label: "index.html", path: "C:\\site\\index.html", url: null });
  });

  it("stays a web address when the call named a scheme other than file:, a host and its port, or a host with no scheme", () => {
    expect(opened("https://github.com/with-hide/hide/pull/1", "v2")).toMatchObject({ id: "v2", kind: "page", label: "github.com/with-hide/hide/pull/1", path: null, url: "https://github.com/with-hide/hide/pull/1" });
    expect(opened("localhost:3000/docs")).toMatchObject({ path: null, url: "localhost:3000/docs" });
    expect(opened("about:blank")).toMatchObject({ path: null, url: "about:blank" });
    // `hide browser open` loads these over https unless such a file is there, which the record does not say.
    expect(opened("example.com")).toMatchObject({ kind: "page", label: "example.com", path: null, url: "example.com" });
    expect(opened("github.com/with-hide/hide/pull/1")).toMatchObject({ path: null, url: "github.com/with-hide/hide/pull/1" });
    expect(opened("[::1]:5173/docs")).toMatchObject({ path: null, url: "[::1]:5173/docs" });
  });

  it("reads a host whose path ends in a page file as that file, the one spelling the record cannot settle", () => {
    // Chosen: only the call's look at its folder tells `example.com/index.html` the file from the site.
    expect(opened("example.com/index.html")).toMatchObject({ path: "example.com/index.html", url: null });
    // A file address of another host names no file here.
    expect(opened("file://server/share/a.html")).toMatchObject({ path: null, url: "file://server/share/a.html" });
  });
});
