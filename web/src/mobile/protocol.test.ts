import { describe, expect, it } from "vitest";
import table from "../../../contracts/notice-surfaces.json";
import { initializeInterfaceI18n } from "../i18n/instance";
import { AGENT_UNLISTED, MAX_MESSAGES, MAX_UPDATES, agentSince, agentWorking, boxDrawingRow, messageCount, messageUpdates, type PhoneThreadUpdate, headerLine, listedAgents, machinesName, mergeConversation, messageTime, noticeText, openKey, parseFragment, replyMessage, replyProblem, rowsProblem, MAX_FRAME_BYTES, REQUEST_ID_BYTES, staleTags, OWN_LINE_OF, type AgentGroup, type ConversationMessage, type PhoneAgent } from "./protocol";

const korean = initializeInterfaceI18n("ko").getFixedT(null, "translation");

describe("parseFragment", () => {
  it("reads a deep link to one agent", () => {
    expect(parseFragment(`#open=${encodeURIComponent("local|p1")}`).open).toEqual({ device_id: "local", pane_id: "p1" });
    expect(parseFragment("#open=nobar").open).toBeNull();
  });

  it("keeps a remote pane id whole after the device", () => {
    expect(openKey("dev-1|remote:dev-1:pane:w1-2")).toEqual({ device_id: "dev-1", pane_id: "remote:dev-1:pane:w1-2" });
    expect(openKey("|p")).toBeNull();
  });
});

describe("replyProblem", () => {
  const key = { device_id: "0f8e2c1a-7b3d-4e5f-9a6b-1c2d3e4f5a6b", pane_id: "w12:p34" };
  /** The bytes hided reads for this reply, sent under the longest request id the phone makes. */
  const sent = (text: string) => new TextEncoder().encode(JSON.stringify(replyMessage(key, text, "x".repeat(REQUEST_ID_BYTES)))).length;
  /** The longest run of `unit` that still fits one message, found from the message's own bytes. */
  const longest = (unit: string) => {
    let [fits, over] = [0, MAX_FRAME_BYTES];
    while (over - fits > 1) {
      const middle = Math.floor((fits + over) / 2);
      if (sent(unit.repeat(middle)) <= MAX_FRAME_BYTES) fits = middle;
      else over = middle;
    }
    return unit.repeat(fits);
  };

  it("keeps a computer before answering to one line of 2,000 characters", () => {
    expect(replyProblem("  ", false)).toBe("empty");
    expect(replyProblem("가".repeat(2000), false)).toBeNull();
    expect(replyProblem("x".repeat(2001), false)).toBe("too_long");
    expect(replyProblem("a\nb", false)).toBe("control_characters");
    expect(replyProblem("yes, 계속", false)).toBeNull();
  });

  it("takes new lines and tabs from a computer that answers, and refuses every other control character", () => {
    expect(replyProblem(" \n\t ", true, key)).toBe("empty");
    expect(replyProblem("첫 줄\n둘째 줄\tA", true, key)).toBeNull();
    expect(replyProblem("x".repeat(2001), true, key)).toBeNull();
    expect(replyProblem("a\rb", true, key)).toBe("control_characters");
    expect(replyProblem("a\u001b[201~b", true, key)).toBe("control_characters");
  });

  it("refuses a reply one byte past one phone message, its escapes counted", () => {
    // A new line and a quote each take two bytes of JSON and a Korean syllable three, so the longest reply differs by what it holds.
    for (const unit of ["a", "a\n", "\"", "a\t", "가"]) {
      const fits = longest(unit);
      expect(sent(fits)).toBeLessThanOrEqual(MAX_FRAME_BYTES);
      expect(replyProblem(fits, true, key)).toBeNull();
      expect(sent(fits + unit)).toBeGreaterThan(MAX_FRAME_BYTES);
      expect(replyProblem(fits + unit, true, key)).toBe("too_long");
    }
    // hided's own rule, 16 KiB of text, never refuses what one message carries.
    expect(new TextEncoder().encode(longest("a")).length).toBeLessThan(16 * 1024);
  });
});

function agent(group: AgentGroup["group"], pane: string, root = pane, demand = ""): PhoneAgent {
  return {
    device_id: "local",
    pane_id: pane,
    root_pane_id: root,
    group,
    mark: "turn",
    wait: null,
    descendants_working: 0,
    agent_kind: "claude",
    title: pane,
    place: null,
    device_label: null,
    changed_at_unix_ms: null,
    line: null,
    status_code: "unknown",
    demand,
    emphasized: group === "needs_you" || group === "done",
    // Frozen pre-refactor phone values, including the read-question difference.
    holds_notification: group === "needs_you" || group === "done" || ["question", "approval", "error"].includes(demand),
  };
}

describe("staleTags", () => {
  // A line of 내 차례 that is no agent's (PRD Hide Bot 2 B37): its notice stands while its own frame lists it, and before
  // that frame came at all.
  it("keeps a bot's, a mission's or an automation's notice while its frame lists it", () => {
    const tags = ["hide:bot|desk:12:40", "hide:bot|desk:12:38", "hide:mission|m1", "hide:automation|nightly"];
    expect(staleTags(tags, [], { bot: ["desk:12:40"], mission: [], automation: null })).toEqual(["hide:bot|desk:12:38", "hide:mission|m1"]);
    expect(staleTags(tags, [])).toEqual([]);
  });

  // mission-126: several lines rung as one stand while anything of that computer's 내 차례 stands, and before every frame came.
  it("closes a batch of 내 차례 only once nothing of its computer waits", () => {
    const batch = ["hide:list|1700000000000-3"];
    const none = { bot: [], mission: [], automation: [] };
    expect(staleTags(batch, [], none)).toEqual(batch);
    expect(staleTags(batch, [], { ...none, automation: null }), "before the automations frame came").toEqual([]);
    expect(staleTags(batch, [], { ...none, mission: ["m1"] })).toEqual([]);
    expect(staleTags(batch, [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...agent("needs_you", "root") }] }], none)).toEqual([]);
    expect(staleTags(batch, [{ group: "needs_you", count: 2, rows: [] }], none), "a folded line still waits").toEqual([]);
  });

  it("retains a read root question even though its group is Seen", () => {
    expect(staleTags(["local|root"], [{ group: "seen", count: 1, rows: [{ kind: "agent", ...agent("seen", "root", "root", "question") }] }])).toEqual([]);
    expect(staleTags(["local|root"], [{ group: "seen", count: 1, rows: [{ kind: "agent", ...agent("seen", "root") }] }])).toEqual(["local|root"]);
  });

  it("keeps the notification of a root still waiting or done, through a child's request", () => {
    const groups: AgentGroup[] = [
      { group: "needs_you", count: 1, rows: [{ kind: "agent", ...agent("needs_you", "child", "root") }] },
      { group: "seen", count: 1, rows: [{ kind: "agent", ...agent("seen", "other") }] },
    ];
    expect(staleTags(["local|root", "local|other", "local|gone"], groups)).toEqual(["local|other", "local|gone"]);
  });

  it("keeps a root's notification while a delegated child, only ever Working, still asks", () => {
    const groups: AgentGroup[] = [
      { group: "working", count: 1, rows: [{ kind: "agent", ...agent("working", "child", "root", "question") }] },
      { group: "seen", count: 1, rows: [{ kind: "agent", ...agent("seen", "root") }] },
    ];
    expect(staleTags(["local|root"], groups)).toEqual([]);
    expect(staleTags(["local|root"], [{ group: "seen", count: 1, rows: [{ kind: "agent", ...agent("seen", "root") }] }])).toEqual(["local|root"]);
  });
});

describe("header", () => {
  it("counts the other phones beside the Mac's name", () => {
    expect(headerLine(korean, "mac", 1)).toBe("mac · 폰 1대 더 연결됨");
    expect(headerLine(korean, "mac", 0)).toBe("mac");
  });
});

describe("rowsProblem", () => {
  it("names a closed pane and a device that is not connected (B28)", () => {
    expect(rowsProblem("ok")).toBeNull();
    expect(noticeText(korean, rowsProblem("gone")!)).toBe("이 터미널은 더 이상 열려 있지 않아요.");
    // Over the conversation, 볼 것 and a View the same gone agent is one no longer in the list, never a terminal.
    expect(noticeText(korean, AGENT_UNLISTED)).toBe("이 에이전트는 이제 목록에 없어요. 답장은 보낼 수 없어요.");
    expect(noticeText(korean, rowsProblem("device_unreachable")!)).toBe("이 에이전트의 기기가 연결돼 있지 않아요.");
  });
});

describe("boxDrawingRow", () => {
  it("is a row of box-drawing characters and spaces only", () => {
    expect(boxDrawingRow("─".repeat(200))).toBe(true);
    expect(boxDrawingRow("  ╭────╮  ")).toBe(true);
    expect(boxDrawingRow("│ ❯ ")).toBe(false);
    expect(boxDrawingRow("── 3 files ──")).toBe(false);
    expect(boxDrawingRow("")).toBe(false);
    expect(boxDrawingRow("    ")).toBe(false);
  });
});

describe("mergeConversation", () => {
  const message = (id: number): ConversationMessage => ({ id, who: "agent", text: `m${id}`, truncated: false, at_ms: 0 });
  const ids = (list: { id: number }[]) => list.map((item) => item.id);
  const empty = { updates: [], parts: {}, sessions: {} };
  const words = (id: number): PhoneThreadUpdate => ({ id, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: `w${id}` } } });
  const call = (id: number): PhoneThreadUpdate => ({ id, update: { sessionUpdate: "tool_call", toolCallId: `c${id}`, title: "", kind: "execute", status: "completed" } });

  it("replaces on a fresh page, prepends an older one, and appends once each", () => {
    const fresh = mergeConversation(null, { mode: "reset", messages: [message(30), message(40)], before: 30 });
    expect(fresh).toEqual({ messages: [message(30), message(40)], ...empty, before: 30 });
    const older = mergeConversation(fresh, { mode: "older", messages: [message(10), message(20), message(30)], before: null });
    expect(ids(older.messages)).toEqual([10, 20, 30, 40]);
    expect(older.before).toBeNull();
    const appended = mergeConversation(older, { mode: "append", messages: [message(40), message(50)] });
    expect(ids(appended.messages)).toEqual([10, 20, 30, 40, 50]);
    expect(mergeConversation(appended, { mode: "reset", messages: [message(60)], before: 60 })).toEqual({ messages: [message(60)], ...empty, before: 60 });
  });

  it("merges a thread's updates the same way, a later page's parts and places winning", () => {
    const fresh = mergeConversation(null, { mode: "reset", updates: [words(30), call(31)], parts: { c31: { kind: "plan" } }, sessions: {}, before: 30 });
    const older = mergeConversation(fresh, { mode: "older", updates: [words(10), call(20), words(30)], parts: { c20: { kind: "plan" } }, sessions: { a: { pane_id: "p", machine: "m" } }, before: null });
    expect(ids(older.updates)).toEqual([10, 20, 30, 31]);
    expect(Object.keys(older.parts).sort()).toEqual(["c20", "c31"]);
    const appended = mergeConversation(older, { mode: "append", updates: [call(31), words(32)] });
    expect(ids(appended.updates)).toEqual([10, 20, 30, 31, 32]);
    expect(messageCount(appended)).toBe(3);
  });

  it("replaces the part of the live page the computer read otherwise, from the id it names", () => {
    const held = mergeConversation(null, { mode: "reset", updates: [words(10), call(11), words(12)], parts: {}, sessions: {}, before: null });
    const next = mergeConversation(held, { mode: "append", drop_from: 11, updates: [call(13), words(14)] });
    expect(ids(next.updates)).toEqual([10, 13, 14]);
    expect(ids(mergeConversation(next, { mode: "append", updates: [words(15)] }).updates)).toEqual([10, 13, 14, 15]);
  });

  it("drops the oldest past the cap and keeps the page before them readable", () => {
    const full = { messages: Array.from({ length: MAX_MESSAGES }, (_, index) => message(index + 1)), ...empty, before: null };
    const next = mergeConversation(full, { mode: "append", messages: [message(MAX_MESSAGES + 1)] });
    expect(next.messages).toHaveLength(MAX_MESSAGES);
    expect(next.messages[0]?.id).toBe(2);
    expect(next.before).toBe(2);
  });

  it("counts a thread's words against the cap and drops the work before the oldest kept", () => {
    const updates = Array.from({ length: MAX_MESSAGES }, (_, index) => [call(index * 2 + 1), words(index * 2 + 2)]).flat();
    const next = mergeConversation({ messages: [], ...empty, updates, before: null }, { mode: "append", updates: [words(10_000)] });
    expect(messageCount(next)).toBe(MAX_MESSAGES);
    expect(next.updates[0]?.id).toBe(3);
    expect(next.before).toBe(3);
  });

  it("holds a session of calls alone to the update cap, and keeps only the parts and places the kept updates name", () => {
    const place = { pane_id: "p", machine: "m" };
    const frame = (from: number, to: number) => {
      const ids = Array.from({ length: to - from + 1 }, (_, index) => from + index);
      return {
        updates: ids.map(call),
        parts: Object.fromEntries(ids.map((id) => [`c${id}`, { kind: "letter" as const, to: `agent-${id}`, body: null, letter_kind: null, reply_to: null }])),
        sessions: Object.fromEntries(ids.map((id) => [`agent-${id}`, place])),
      };
    };
    const full = mergeConversation(null, { mode: "reset", ...frame(1, MAX_UPDATES), before: null });
    const held = mergeConversation(full, { mode: "append", ...frame(MAX_UPDATES + 1, MAX_UPDATES + 500) });
    expect(held.updates).toHaveLength(MAX_UPDATES);
    expect(held.updates[0]?.id).toBe(501);
    expect(held.before).toBe(501);
    expect(Object.keys(held.parts)).toHaveLength(MAX_UPDATES);
    expect(held.parts.c500).toBeUndefined();
    expect(held.parts.c501).toEqual({ kind: "letter", to: "agent-501", body: null, letter_kind: null, reply_to: null });
    expect(Object.keys(held.sessions)).toHaveLength(MAX_UPDATES);
    expect(held.sessions["agent-500"]).toBeUndefined();
    expect(held.sessions["agent-501"]).toEqual(place);
    // An older page past the cap keeps its newest part and asks for none before it.
    const almost = mergeConversation(null, { mode: "reset", ...frame(1_000, 1_000 + MAX_UPDATES - 2), before: 999 });
    const older = mergeConversation(almost, { mode: "older", ...frame(400, 999), before: 399 });
    expect(older.updates).toHaveLength(MAX_UPDATES);
    expect(older.updates[0]?.id).toBe(999);
    expect(older.before).toBeNull();
    expect(older.parts.c998).toBeUndefined();
    expect(older.sessions["agent-998"]).toBeUndefined();
    // The live page read otherwise drops the parts and places only the updates it replaced named.
    const replaced = mergeConversation(mergeConversation(null, { mode: "reset", ...frame(1, 5), before: null }), { mode: "append", drop_from: 2, ...frame(6, 6) });
    expect(replaced.updates.map((item) => item.id)).toEqual([1, 6]);
    expect(Object.keys(replaced.parts).sort()).toEqual(["c1", "c6"]);
    expect(Object.keys(replaced.sessions).sort()).toEqual(["agent-1", "agent-6"]);
  });
});

describe("messageUpdates", () => {
  it("draws a computer before the thread through the thread's updates: words, an interruption, photos and files", () => {
    const updates = messageUpdates([
      { id: 10, who: "you", text: "보여 줘", truncated: false, at_ms: 5, images: 1, files: ["a.png"] },
      { id: 20, who: "agent", text: "네", truncated: true, at_ms: 6 },
      { id: 30, who: "stopped", text: "", truncated: false, at_ms: 7 },
    ]);
    expect(updates.map(({ update }) => [update.sessionUpdate, update.sessionUpdate === "user_message_chunk" || update.sessionUpdate === "agent_message_chunk" ? update.content.type : null])).toEqual([
      ["user_message_chunk", "text"], ["user_message_chunk", "image"], ["user_message_chunk", "resource_link"], ["agent_message_chunk", "text"], ["tool_call_update", null],
    ]);
    expect(updates[3]!.update).toMatchObject({ content: { text: "네…" }, _meta: { hide: { at_ms: 6 } } });
    // The stop is the turn's end, as the thread's reader marks it.
    expect(updates[4]!.update).toMatchObject({ _meta: { hide: { at_ms: 7, turn_end: { reason: "interrupted" } } } });
    expect(new Set(updates.map(({ id }) => id)).size).toBe(updates.length);
  });
});

describe("agentWorking", () => {
  it("reads the row's working value, and an older Mac's status without it", () => {
    expect(agentWorking({ working: false, status_code: "working" })).toBe(false);
    expect(agentWorking({ working: true, status_code: "idle" })).toBe(true);
    expect(agentWorking({ status_code: "working" })).toBe(true);
  });
});

describe("messageTime", () => {
  it("is the hour and minute today, with the day before today", () => {
    const now = new Date(2026, 8, 29, 15, 0);
    expect(messageTime(new Date(2026, 8, 29, 9, 5).getTime(), now)).toBe("09:05");
    expect(messageTime(new Date(2026, 8, 28, 23, 41).getTime(), now)).toBe("9/28 23:41");
  });
});

describe("the tree and the machines of the list", () => {
  it("reaches a nested child, shown or folded, wherever it stands", () => {
    const parent = { ...agent("working", "root"), children: [agent("working", "child", "root")], more_children: [agent("working", "later", "root")] };
    const groups: AgentGroup[] = [{ group: "working", count: 1, rows: [{ kind: "agent", ...parent }] }];
    expect(listedAgents(groups).map((row) => row.pane_id)).toEqual(["root", "child", "later"]);
    // A child that holds a notification keeps its root's.
    const asking = { ...parent, children: [{ ...agent("working", "child", "root", "question") }] };
    expect(staleTags(["local|root"], [{ group: "working", count: 1, rows: [{ kind: "agent", ...asking, holds_notification: false }] }])).toEqual([]);
  });

  it("names the Mac with the devices it reaches that are connected", () => {
    const devices = [
      { device_id: "local", label: null, local: true as const, connected: true, needs_you: 0, working: 0 },
      { device_id: "mini", label: "Mac mini", connected: true, needs_you: 0, working: 0 },
      { device_id: "old", label: "Old box", connected: false, needs_you: 0, working: 0 },
    ];
    expect(machinesName("MacBook Pro", devices)).toBe("MacBook Pro + Mac mini");
    expect(machinesName("MacBook Pro", devices.slice(0, 1))).toBe("MacBook Pro");
  });
});

describe("agentSince", () => {
  const left = { background: 0, children: 0, subagents: 0 };
  // mission-115 turn-readers 6c: a resting row counts from its last turn's start, as the desktop's row does, whatever
  // the agent; never from the last state change, which reads `쉬는 중 0초` right after the turn rests.
  it("counts a resting row from its last turn's start, for every agent alike", () => {
    for (const agent_kind of ["claude", "codex"]) {
      const resting = { agent_kind, group: "seen" as const, changed_at_unix_ms: 9_000, turn: { phase: "resting" as const, rested_start_unix_ms: 2_000, left } };
      expect(agentSince(resting)).toBe(2_000);
    }
    expect(agentSince({ group: "working", changed_at_unix_ms: 9_000, turn: { phase: "working", started_at_unix_ms: 5_000, left } })).toBe(5_000);
    expect(agentSince({ group: "seen", changed_at_unix_ms: 9_000, turn: { phase: "resting", left } })).toBe(9_000);
  });

  // mission-131 (operator 2026-12-05 "맞춰줘"): a row's time is the desktop 태스크 row's. An approval waiting since 100 reads from
  // then, not from its old turn's start; a read ask from when it was asked; a Mac that sends neither time counts from the turn.
  it("counts a row from the moment the desktop's task row counts it from", () => {
    const turn = { phase: "asking" as const, started_at_unix_ms: 5_000, left };
    expect(agentSince({ group: "needs_you", changed_at_unix_ms: 9_000, turn, request_since_unix_ms: 8_000 })).toBe(8_000);
    expect(agentSince({ group: "seen", read: true, changed_at_unix_ms: 9_000, turn, request_since_unix_ms: 8_000, revisit_since_unix_ms: 7_000 })).toBe(7_000);
    expect(agentSince({ group: "working", changed_at_unix_ms: 9_000, turn, request_since_unix_ms: 8_000 })).toBe(5_000);
    expect(agentSince({ group: "needs_you", changed_at_unix_ms: 9_000, turn })).toBe(5_000);
  });
});

// mission-135: every kind the notice table shows a phone is drawn, by an agent's row or by one of its own lines.
it("draws every kind the notice table shows a phone, as an agent's row or one of its own lines", () => {
  const rows = new Set(["agent_turn", "device_agent_turn", "agent_done", "agent_working", "agent_resting"]);
  const kinds = (table as unknown as { kinds: { kind: string; shows: Record<string, string | null> }[] }).kinds;
  const shown = kinds.filter(({ shows }) => shows.phone !== null).map(({ kind }) => kind);
  expect(shown.filter((kind) => !rows.has(kind) && !(kind in OWN_LINE_OF))).toEqual([]);
  // A kind shown in the 미션 tab alone (a thread's mission, with-hide/hide issue 3802) is drawn there by `missionEntries`, which reads any
  // item at a mission's place; it is no line of the agent list.
  const tabOnly = kinds.filter(({ shows }) => shows.phone === null && shows.phone_missions !== null).map(({ kind }) => kind);
  expect(tabOnly.filter((kind) => kind in OWN_LINE_OF)).toEqual([]);
});
