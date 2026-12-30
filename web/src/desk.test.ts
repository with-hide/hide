import { describe, expect, it } from "vitest";
import { answeredLine, agentPickable, approvalButtons, askPlace, deskAgentWord, failureReason, deskPhase, markedMention, mentionParts, mentionWords, outputKindOf, sessionFacts, livePane, textMentions, threadTurnLine, ENDED_JOB_STATES, jobDimmed, threadLines, type AcpSessionUpdate, type DeskAgent, type DeskJob, type DeskOption } from "./desk";
import { threadReference } from "./agentReference";
import type { AgentRow, DeskRecord } from "./snapshot";
import { conversationTurns } from "./components/conversation/rows";

/** A card by its place, or by what its agent does while it is open. */
type Shown = DeskJob["state"] | NonNullable<DeskJob["activity"]>;
const ACTIVITIES: readonly string[] = ["working", "asking", "done", "sleeping"];
const placed = (shown: Shown): Pick<DeskJob, "state" | "activity"> => (ACTIVITIES.includes(shown) ? { state: "open", activity: shown as DeskJob["activity"] } : { state: shown as DeskJob["state"], activity: null });
const job = (id: string, shown: Shown, extra: Partial<DeskJob> = {}): DeskJob => ({
  id, agent_id: null, pane_id: `pane-${id}`, title: id, agent_kind: "claude", project: { workspace_id: "w", label: "w" }, location: { kind: "checkout", label: "w" },
  ...placed(shown), queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [],
  outputs_more: false, thread: null, bot: null, ...extra,
});

const text = (sessionUpdate: "user_message_chunk" | "agent_message_chunk", words: string): AcpSessionUpdate => ({ sessionUpdate, content: { type: "text", text: words } });

describe("a failed turn's reason (B5)", () => {
  it("drops the protocol's error name, and is none when the reply above already says it", () => {
    expect(failureReason("Internal error: API Error: 400 거부", null)).toBe("API Error: 400 거부");
    expect(failureReason("Internal error: API Error: 400 거부", "API Error: 400 거부")).toBeNull();
    expect(failureReason("Rate limit reached", "다른 말")).toBe("Rate limit reached");
    expect(failureReason(null, null)).toBeNull();
    expect(failureReason("Internal error:", null)).toBeNull();
  });
});

describe("what counts as an output (D-65, B30)", () => {
  it("keeps images, pages, PRs and readable documents and leaves out code, diffs, logs and Hide AI's names", () => {
    expect((["image", "page", "pr", "markdown", "pdf", "html", "code", "diff", "log", "hide_ai"] as const).map(outputKindOf)).toEqual(["image", "page", "pr", "doc", "doc", "doc", null, null, null, null]);
  });
});

describe("a thread's lines (B25, B26)", () => {

  it("joins one speaker's chunks and starts a new line where the speaker changes", () => {
    const lines = threadLines([text("user_message_chunk", "하나"), text("agent_message_chunk", "둘"), text("agent_message_chunk", " 셋"), text("user_message_chunk", "넷")]);
    expect(lines.map((line) => [line.kind, "text" in line ? line.text : null])).toEqual([["user", "하나"], ["agent", "둘 셋"], ["user", "넷"]]);
  });

  it("folds a call's updates into the call: its status, a shell command as its input, and the update's content replacing the call's", () => {
    const [line] = threadLines([
      { sessionUpdate: "tool_call", toolCallId: "t", title: "Bash", kind: "execute", status: "pending", rawInput: { command: "pnpm test" }, content: [{ type: "content", content: { type: "text", text: "old" } }] },
      { sessionUpdate: "tool_call_update", toolCallId: "t", status: "failed", content: [{ type: "content", content: { type: "text", text: "1 failed" } }, { type: "diff", path: "a.ts", oldText: "a", newText: "b" }] },
    ]);
    expect(line).toMatchObject({ kind: "tool", status: "failed", input: "pnpm test", output: "1 failed", diffs: [{ path: "a.ts", newText: "b" }] });
  });

  it("draws a call the reader turned into a Hide part as that part, and an update for it changes nothing", () => {
    const peer = { name: "worker", mark: "going" as const, agent_kind: "codex" };
    const lines = threadLines(
      [{ sessionUpdate: "tool_call", toolCallId: "h", title: "Bash", kind: "execute", rawInput: { command: "hide request send worker --intent retry" } }, { sessionUpdate: "tool_call_update", toolCallId: "h", status: "completed" }],
      { h: { kind: "letter", peer, body: "다시 올려줘", letterKind: null, target: "letter:worker" } },
    );
    expect(lines).toEqual([{ kind: "hide", id: "h", at: "u0", part: { kind: "letter", peer, body: "다시 올려줘", letterKind: null, target: "letter:worker" }, command: "hide request send worker --intent retry" }]);
  });

  it("starts a new line where one speaker's message ends and the next begins", () => {
    const chunk = (messageId: string, words: string): AcpSessionUpdate => ({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: words }, messageId });
    const lines = threadLines([chunk("m1", "하나"), chunk("m1", " 둘"), chunk("m2", "셋")]);
    expect(lines.map((line) => "text" in line && line.text)).toEqual(["하나 둘", "셋"]);
  });

  it("shows a shell call's command as its input and no other call's input", () => {
    const [line] = threadLines([{ sessionUpdate: "tool_call", toolCallId: "e", title: "Edit a.ts", kind: "edit", rawInput: { path: "a.ts", content: "x".repeat(10_000) } }]);
    expect(line).toMatchObject({ kind: "tool", input: null });
  });

  it("keeps a letter apart from the operator's own words by its origin", () => {
    const lines = threadLines([text("user_message_chunk", "내 말"), { sessionUpdate: "user_message_chunk", content: { type: "text", text: "편지" }, _meta: { hide: { origin: "letter" } } }]);
    expect(lines.map((line) => line.kind === "user" && line.origin)).toEqual(["operator", "letter"]);
  });
});

describe("what the working line says (feedback 1 c3)", () => {
  it("says Desk's running step, else answering once it wrote, else thinking", () => {
    expect(deskPhase("files", "찾아보겠습니다.")).toBe("files");
    expect(deskPhase(null, "찾아보겠습니다.")).toBe("answering");
    expect(deskPhase(undefined, null)).toBe("thinking");
  });
});

// Mission-132: from the moment a bot thread's message is sent, its line counts from that send through loading, a place
// in the seat line, then what its agent does.
describe("a Hide Bot thread's working line (mission-132)", () => {
  const live = { text: "", started_at_ms: 2_000, step: null, lines: [], lines_cut: 0, mentions: [], missions: [] };
  const quiet = { state: "done", wait: null, blocked: null } as const;
  it("counts from the send through loading, then thinking and the agent's step", () => {
    expect(threadTurnLine({ ...live, sent_at_ms: 1_000, loading: true }, quiet, false, null)).toEqual({ phase: "loading", since: 1_000 });
    expect(threadTurnLine({ ...live, sent_at_ms: 1_000 }, quiet, false, null)).toEqual({ phase: "thinking", since: 1_000 });
    expect(threadTurnLine({ ...live, sent_at_ms: 1_000, step: "other" }, quiet, false, null)).toEqual({ phase: "other", since: 1_000 });
    expect(threadTurnLine(live, quiet, false, null), "a core before sent_at_ms counts from the turn's start").toEqual({ phase: "thinking", since: 2_000 });
  });
  it("says the place in the seat line while a message waits for a seat, and loading when it is about to take one", () => {
    expect(threadTurnLine(null, { state: "waiting", wait: 2, blocked: null }, false, 900)).toEqual({ phase: "waiting", since: 900, place: 2 });
    expect(threadTurnLine(null, { state: "waiting", wait: null, blocked: null }, false, 900)).toEqual({ phase: "loading", since: 900 });
  });
  it("says nothing while a card asks, while its agent cannot take the message, or while nothing runs", () => {
    expect(threadTurnLine({ ...live, loading: true }, quiet, true, null)).toBeNull();
    expect(threadTurnLine(null, { state: "waiting", wait: null, blocked: "signed_out" }, false, 900)).toBeNull();
    expect(threadTurnLine(null, quiet, false, null)).toBeNull();
  });
});

// PRD bot-thread-analysis D-07, B6: once Hide AI's line for the turn came, the working line says it in place of the
// word, with the same time; before it came, a seat's wait and its opening keep their words.
describe("a Hide Bot thread's working line says Hide AI's turn line (bot-thread-analysis B6)", () => {
  const live = { text: "", started_at_ms: 2_000, sent_at_ms: 1_000, step: null, lines: [], lines_cut: 0, mentions: [], missions: [] };
  const said = { state: "thinking", wait: null, blocked: null, working_line: "시안 두 개 만드는 중" } as const;
  it("says the line while its agent works, with the time from the send", () => {
    expect(threadTurnLine({ ...live, step: "other" }, said, false, null)).toEqual({ phase: "other", since: 1_000, line: "시안 두 개 만드는 중" });
    expect(threadTurnLine(null, said, false, null)).toEqual({ phase: "thinking", since: null, line: "시안 두 개 만드는 중" });
  });
  it("keeps the words before the line came, while the seat opens or waits, and says nothing while a card asks", () => {
    expect(threadTurnLine({ ...live, step: "other" }, { ...said, working_line: undefined }, false, null)).toEqual({ phase: "other", since: 1_000 });
    expect(threadTurnLine({ ...live, loading: true }, said, false, null)).toEqual({ phase: "loading", since: 1_000 });
    expect(threadTurnLine(null, { ...said, state: "waiting", wait: 2 }, false, 900)).toEqual({ phase: "waiting", since: 900, place: 2 });
    expect(threadTurnLine(live, said, true, null)).toBeNull();
  });
});

describe("a Desk message's mentions (B18)", () => {
  it("reads each mention by its own marked token, so a path or a name with spaces stays whole", () => {
    const project = { kind: "project" as const, id: "~/work/my app", name: "my app" };
    const session = { kind: "session" as const, id: "agent-7", name: "mention 버튼 정리" };
    const parts = mentionParts("@project(~/work/my app my app) 정리하고 @session(agent-7 mention 버튼 정리)에 알려줘 @me", [project, session], markedMention);
    expect(parts).toEqual([project, " 정리하고 ", session, "에 알려줘 @me"]);
  });
});

describe("the threads words name (mission-132)", () => {
  it("reads a thread's token by its number, and a token whose id is no number as words", () => {
    expect(textMentions("이어서 @thread(18 커리큘럼 정리), 그리고 @thread(x 7)", [])).toEqual([{ kind: "thread", id: "18", name: "커리큘럼 정리" }]);
  });

  it("reads a pane's thread reference as its chip only on the machine it names", () => {
    const reference = threadReference("Hide", 18, "커리큘럼 (2차) 정리", "mac-a");
    const text = `${reference} 이거 이어서 해 줘`;
    const [chip] = textMentions(text, [], "mac-a");
    expect(chip).toEqual({ kind: "thread", id: "18", name: "커리큘럼 (2차) 정리", spelt: reference });
    expect(mentionParts(text, [chip!], markedMention)).toEqual([chip, " 이거 이어서 해 줘"]);
    expect(textMentions(text, [], "mac-b"), "another machine's thread of the same number").toEqual([]);
    expect(textMentions(text, []), "no machine known").toEqual([]);
    expect(textMentions("@Hide #18 정리 (thread 19, device mac-a)", [], "mac-a"), "a name and an address that disagree").toEqual([]);
  });
});

describe("mentionWords", () => {
  it("reads each session, project and thread mention as the name its chip shows, a path with spaces too, and leaves other words", () => {
    expect(mentionWords("서명은 @session(h1:p2 release-check)에서 보고 @project(~/projects/shop-app shop-app)에 올려요")).toBe("서명은 release-check에서 보고 shop-app에 올려요");
    expect(mentionWords("@session(w1:p3 Windows 설치 확인) 끝났어요 @someone")).toBe("Windows 설치 확인 끝났어요 @someone");
    expect(mentionWords("@project(~/work/my app my app) 정리하고 @thread(9 1.3.1 릴리스 준비됐어?) 이어서")).toBe("my app 정리하고 1.3.1 릴리스 준비됐어? 이어서");
  });

  it("reads a reply's automation and mission as their names (PRD bot-automation B7)", () => {
    expect(mentionWords("자동화를 만들었어요: @automation(8b8u63 proj README 요약)")).toBe("자동화를 만들었어요: proj README 요약");
    expect(mentionWords("@mission(mission-63 결제 흐름 정리) 띄웠어요")).toBe("결제 흐름 정리 띄웠어요");
  });
});

describe("a letter's sender and a command's start (B25, D-75)", () => {
  it("names who a letter came from as its chip draws them, and keeps when a call was made", () => {
    const chip = (name: string) => ({ name: `chip:${name}`, mark: "going" as const, agent_kind: "codex" });
    const lines = threadLines([
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "다시 " }, _meta: { hide: { origin: "letter", from: "lead" } } },
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "올려줘" }, _meta: { hide: { origin: "letter", from: "lead" } } },
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "고마워" }, _meta: { hide: { origin: "letter", from: "review" } } },
      text("user_message_chunk", "내 말"),
      { sessionUpdate: "tool_call", toolCallId: "c", title: "Bash", kind: "execute", status: "in_progress", _meta: { hide: { at_ms: 1_793_000_000_000 } } },
    ], {}, chip);
    expect(lines.map((line) => (line.kind === "user" ? [line.text, line.peer?.name ?? null] : [line.kind, line.kind === "tool" ? line.startedAtMs : null]))).toEqual([
      ["다시 올려줘", "chip:lead"],
      ["고마워", "chip:review"],
      ["내 말", null],
      ["tool", 1_793_000_000_000],
    ]);
  });
});

describe("where a question Hide found was asked (Doop N3 가)", () => {
  const answer = (words: string, at: number | null): AcpSessionUpdate => ({ sessionUpdate: "agent_message_chunk", messageId: words, content: { type: "text", text: words }, ...(at === null ? {} : { _meta: { hide: { at_ms: at } } }) });
  const lines = threadLines([
    text("user_message_chunk", "스크린샷 찍어 줘"),
    answer("라이트를 찍었어요. 다크도 찍을까요?", 1_000),
    text("user_message_chunk", "결제해놨어"),
    answer("본인 확인은 직접 해 줄 수 있어?", 2_000),
    text("user_message_chunk", "응"),
    answer("끝났어요.", 3_000),
  ]);
  const turns = conversationTurns(lines);
  const read = { olderLeft: false, settled: true };

  it("is the newest answer by the time it was found that holds the question's sentence, and where in it", () => {
    const at = (quote: string, time = 3_500) => {
      const place = askPlace(turns, { at_unix_ms: time, quote }, read);
      return place.state === "found" ? [place.line.text, place.line.text.slice(place.sentence!.from, place.sentence!.to)] : place.state;
    };
    expect(at("다크도 찍을까요?")).toEqual(["라이트를 찍었어요. 다크도 찍을까요?", "다크도 찍을까요?"]);
    expect(at("본인 확인은 직접 해 줄 수 있어?", 2_500)).toEqual(["본인 확인은 직접 해 줄 수 있어?", "본인 확인은 직접 해 줄 수 있어?"]);
    // A sentence written after the question was found is not where it was asked.
    expect(at("끝났어요.", 2_500)).toEqual(["본인 확인은 직접 해 줄 수 있어?", "본인 확인은 직접 해 줄 수 있어?"]);
  });

  it("goes to the newest answer by then, lit whole, when no answer holds the sentence as the core read it, and is gone only when no answer was written by then", () => {
    // A reader that wrote the message a little differently: the message is there, so the question goes to it.
    const place = askPlace(turns, { at_unix_ms: 2_500, quote: "본인 확인을 직접 해 주실 수 있나요?" }, read);
    expect(place.state === "found" ? [place.line.text, place.line.text.slice(place.sentence!.from, place.sentence!.to)] : place.state).toEqual(["본인 확인은 직접 해 줄 수 있어?", "본인 확인은 직접 해 줄 수 있어?"]);
    const padded = conversationTurns(threadLines([text("user_message_chunk", "해줘"), answer("\n다크도 찍을까요\n", 1_000)]));
    const whole = askPlace(padded, { at_unix_ms: 1_500, quote: "다크도 찍을까요?" }, read);
    expect(whole.state === "found" ? whole.line.text.slice(whole.sentence!.from, whole.sentence!.to) : whole.state).toBe("다크도 찍을까요");
    // No answer written by the time it was found: gone, whatever its sentence.
    expect(askPlace(turns, { at_unix_ms: 900, quote: "라이트를 찍었어요." }, read).state).toBe("gone");
  });

  it("goes by time alone only for a question kept without its sentence: the last answer written no later than it was found", () => {
    const said = (time: number) => {
      const place = askPlace(turns, { at_unix_ms: time }, read);
      return place.state === "found" ? place.line.text : null;
    };
    expect(said(2_500)).toBe("본인 확인은 직접 해 줄 수 있어?");
    expect(said(2_000)).toBe("본인 확인은 직접 해 줄 수 있어?");
    expect(said(1_200)).toBe("라이트를 찍었어요. 다크도 찍을까요?");
    expect(askPlace(turns, { at_unix_ms: 1_200 }, read)).toMatchObject({ state: "found", sentence: null });
  });

  it("is where a later answer asked it again once its sentence is that answer's, never an older message", () => {
    const again = conversationTurns(threadLines([
      text("user_message_chunk", "배포 준비해 줘"),
      answer("스테이징에 먼저 올릴까요?", 1_000),
      { sessionUpdate: "tool_call", toolCallId: "c", title: "Bash", kind: "execute", status: "completed", _meta: { hide: { at_ms: 1_100 } } },
      answer("도구 실행 결과를 확인해 볼게요.", 1_200),
      text("user_message_chunk", "리뷰가 끝났어요"),
      answer("리뷰를 반영했어요. 이제 스테이징 배포를 시작해도 될까요?", 5_000),
      text("user_message_chunk", "CI가 끝났어요"),
      answer("CI도 통과했어요.", 9_000),
    ]));
    const at = (quote: string) => {
      const place = askPlace(again, { at_unix_ms: 1_200, quoted_at_unix_ms: 5_000, quote }, read);
      return place.state === "found" ? [place.line.text, place.line.text.slice(place.sentence!.from, place.sentence!.to)] : place.state;
    };
    const asked = "리뷰를 반영했어요. 이제 스테이징 배포를 시작해도 될까요?";
    expect(at("이제 스테이징 배포를 시작해도 될까요?")).toEqual([asked, "이제 스테이징 배포를 시작해도 될까요?"]);
    // Worded a little differently by the reader, it is that answer whole; a sentence written after it moves nothing.
    expect(at("이제 배포를 시작할까요?")).toEqual([asked, asked]);
    expect(at("CI도 통과했어요.")).toEqual([asked, asked]);
  });

  it("is not known while pages before remain or the record is being read, and gone once every page is read without it", () => {
    expect(askPlace(turns, { at_unix_ms: 500 }, read).state).toBe("gone");
    expect(askPlace(conversationTurns(threadLines([text("user_message_chunk", "해줘"), answer("할까요?", null)])), { at_unix_ms: 9_000 }, read).state).toBe("gone");
    expect(askPlace(turns, { at_unix_ms: 500 }, { olderLeft: true, settled: true }).state).toBe("unknown");
    expect(askPlace(turns, { at_unix_ms: 500 }, { olderLeft: false, settled: false }).state).toBe("unknown");
  });
});

describe("a waiting card's buttons (D-92, frame A2 가)", () => {
  const option = (id: string, kind: DeskOption["kind"], name = id): DeskOption => ({ id, kind, name });
  const read = (options: DeskOption[]) => approvalButtons(options).map(({ option: one, word }) => [one?.id ?? null, word]);

  it("keeps every answer the agent offers, reject first, then its own others, 항상 허용 and 한 번 허용 last, in the agent's order within each", () => {
    expect(read([option("yes", "allow_once"), option("always", "allow_always"), option("no", "reject_once")])).toEqual([["no", "reject"], ["always", "allow_always"], ["yes", "allow_once"]]);
    expect(read([option("yes", "allow_once"), option("ask", "other"), option("never", "reject_always")])).toEqual([["never", "reject"], ["ask", null], ["yes", "allow_once"]]);
  });

  it("adds Hide's own 거절… to a card that offers no rejecting option, so it ends without 중지", () => {
    expect(read([option("plan", "other"), option("go", "allow_once")])).toEqual([[null, "reject"], ["plan", null], ["go", "allow_once"]]);
    expect(read([])).toEqual([[null, "reject"]]);
  });

  it("labels answers that would read the same word by the agent's own names instead", () => {
    expect(read([option("auto", "allow_always"), option("edits", "allow_always"), option("once", "allow_once"), option("no", "reject_once"), option("never", "reject_always")])).toEqual([
      ["no", null], ["never", null], ["auto", null], ["edits", null], ["once", "allow_once"],
    ]);
  });
});

describe("an agent in Desk's bar (D-79, D-81, B44)", () => {
  const agent = (state: DeskAgent["state"], signed_in: boolean | null): DeskAgent => ({ id: "codex", label: "Codex", state, detail: null, signed_in, login_command: "codex login", models: [], efforts: [] });

  it("says a ready agent's sign-in as Settings reads it, and nothing while that is unread", () => {
    expect(deskAgentWord(agent("ready", true))).toBe("signed_in");
    expect(deskAgentWord(agent("ready", false))).toBe("signed_out");
    expect(deskAgentWord(agent("ready", null))).toBeNull();
  });

  it("says the state of one not ready, whatever its sign-in, so a downloaded adapter never reads as signed in", () => {
    expect(deskAgentWord(agent("preparing", true))).toBe("preparing");
    expect(deskAgentWord(agent("install_failed", true))).toBe("install_failed");
  });

  it("cannot be given an agent switched off, and can be given one signed out", () => {
    expect(agentPickable(agent("off", true))).toBe(false);
    expect(agentPickable(agent("ready", false))).toBe(true);
    expect(agentPickable(agent("preparing", null))).toBe(true);
  });
});

describe("a chip's session (D-86, B50)", () => {
  const row = (pane: string, label: string, extra: Partial<AgentRow> = {}) => ({ pane_id: pane, identity_label: label, mark: "going", agent_kind: "codex", last_prompt_at_unix_ms: 1_000, ...extra }) as AgentRow;
  const rows = new Map([row("w1:p1", "agent-journey", { lineage_parent_pane_id: "w1:p0" }), row("w1:p0", "agent-14586", { mark: "turn", agent_kind: "claude" })].map((one) => [one.pane_id, one]));
  const cards = [job("named", "working", { pane_id: "w1:p1", title: "agent-journey" })];

  it("reads a listed session's name, mark, card, time and parent from its row", () => {
    const facts = sessionFacts(rows, cards, { name: "agent-47656", mark: null, agent_kind: null, pane_id: "w1:p1" });
    expect(facts).toEqual({ listed: true, pane_id: "w1:p1", name: "agent-journey", mark: "going", agent_kind: "codex", card: cards[0], since: 1_000, parent: { name: "agent-14586", mark: "turn", agent_kind: "claude", pane_id: "w1:p0" }, record: null });
  });

  it("reads a session the sidebar no longer lists as gone, with no mark and no card", () => {
    expect(sessionFacts(rows, cards, { name: "m349", mark: "done", agent_kind: "claude", pane_id: "w1:gone" })).toEqual({ listed: false, pane_id: null, name: null, mark: null, agent_kind: null, card: null, since: null, parent: null, record: null });
  });

  // Frame K: a session whose pane is gone reads as Hide's record of it, its card the app's SessionCard of that record.
  it("reads a session the sidebar no longer lists from its record when Hide keeps one: its title, agent, end and card", () => {
    const record: DeskRecord = {
      pane_id: "w1:gone", session: { device_id: "mini", agent: "claude", session_id: "s1" }, agent_kind: "claude", title: "1.3.0 후보 빌드 만들기",
      started_at_unix_ms: 100, ended_at_unix_ms: 900, line: "서명까지 확인했어요", pull_requests: [{ number: 2930, state: "merged" }],
      cwd: "/repo/.worktrees/release-1.3.0-rc9", path: null, project: "/repo/herdr-ide", thread: true,
    };
    const facts = sessionFacts(rows, cards, { name: "m349", mark: "done", agent_kind: "claude", pane_id: "w1:gone" }, { records: [record], moved: [] });
    expect([facts?.listed, facts?.name, facts?.mark, facts?.agent_kind, facts?.since, facts?.record]).toEqual([false, "1.3.0 후보 빌드 만들기", null, "claude", 900, record]);
    expect(facts?.card).toMatchObject({ title: "1.3.0 후보 빌드 만들기", state: "closed", activity: "done", now: "서명까지 확인했어요", pull_requests: [{ number: 2930, state: "merged" }], project: { label: "herdr-ide" }, location: { label: "release-1.3.0-rc9" } });
    // Another pane's record is not this one's.
    expect(sessionFacts(rows, cards, { name: "m350", mark: null, agent_kind: null, pane_id: "w1:other" }, { records: [record], moved: [] })?.record).toBeNull();
  });

  // The audit's 보통 5: a gone pane whose session runs again in another pane is that live session, never its record.
  it("reads a gone pane whose session runs in another pane as that pane's row, with no record", () => {
    const record: DeskRecord = {
      pane_id: "w1:gone", session: { device_id: "mini", agent: "codex", session_id: "s1" }, agent_kind: "codex", title: "옛 기록",
      started_at_unix_ms: 100, ended_at_unix_ms: 900, line: null, pull_requests: [], cwd: null, path: null, project: null, thread: true,
    };
    const facts = sessionFacts(rows, cards, { name: "m349", mark: null, agent_kind: null, pane_id: "w1:gone" }, { records: [record], moved: [{ pane_id: "w1:gone", live_pane_id: "w1:p1" }] });
    expect([facts?.listed, facts?.pane_id, facts?.name, facts?.mark, facts?.record, facts?.card]).toEqual([true, "w1:p1", "agent-journey", "going", null, cards[0]]);
    expect(livePane([{ pane_id: "w1:gone", live_pane_id: "w1:p1" }], "w1:gone")).toBe("w1:p1");
    expect(livePane([{ pane_id: "w1:gone", live_pane_id: "w1:p1" }], "w1:p0")).toBe("w1:p0");
  });

  it("finds a session named only by its name, and leaves one no row carries to its own values", () => {
    expect(sessionFacts(rows, cards, { name: "agent-14586", mark: null, agent_kind: null })?.card).toBeNull();
    expect(sessionFacts(rows, cards, { name: "agent-14586", mark: null, agent_kind: null })?.listed).toBe(true);
    expect(sessionFacts(rows, cards, { name: "nobody", mark: null, agent_kind: null })).toBeNull();
  });
});

// The audit's 사소 3: one set of ended job states for Desk's room and its job card.
describe("an ended job", () => {
  it("is every state no pane comes for, and its card is dimmed unless it failed or its agent still works or asks", () => {
    expect([...ENDED_JOB_STATES].sort()).toEqual(["archived", "cancelled", "closed", "ended", "failed", "moved_out"]);
    const states = ["queued", "starting", "working", "asking", "done", "sleeping", "failed", "cancelled", "closed", "moved_out", "archived"] as const;
    expect(states.filter((state) => jobDimmed(job(state, state)))).toEqual(["cancelled", "closed", "moved_out", "archived"]);
    // Moved out of Desk's group, a session goes on: dimmed only once its agent rests.
    const moved = (activity: DeskJob["activity"]) => jobDimmed(job("m", "moved_out", { activity }));
    expect([moved("working"), moved("asking"), moved("done"), moved(null)]).toEqual([false, false, true, true]);
  });
});

describe("answeredLine", () => {
  // Operator 2026-12-04: what a bot answered in a session's prompt is said in words, never by a key's name, and which
  // choice it picked is never named.
  it("says the typed words, else what the send did, and keeps typed words whole whatever they hold", () => {
    expect(answeredLine({ sent: "[down] [enter]", answer: "chose" })).toEqual({ answer: "chose" });
    expect(answeredLine({ sent: "[esc]", answer: "refused" })).toEqual({ answer: "refused" });
    expect(answeredLine({ sent: "[down]", answer: "typed", words: "[down]" })).toEqual({ words: "[down]" });
    expect(answeredLine({ sent: "Select [enter] [enter]", answer: "typed", words: "Select [enter]" })).toEqual({ words: "Select [enter]" });
  });

  // A line kept before 2026-12-04 has only `sent`: its text, then its keys by name, whole or cut by the line's cap.
  it("reads a line kept before 2026-12-04 by its text, else by its first answering key, and never shows a key", () => {
    expect(answeredLine({ sent: "다시 해 줘" })).toEqual({ words: "다시 해 줘" });
    expect(answeredLine({ sent: "다시 해 줘 [enter]" })).toEqual({ words: "다시 해 줘" });
    expect(answeredLine({ sent: "[enter] 키를 눌러 [x]" })).toEqual({ words: "[enter] 키를 눌러 [x]" });
    expect(answeredLine({ sent: `${"x".repeat(511)}…` })).toEqual({ words: `${"x".repeat(511)}…` });
    for (const cut of [" [en…", " [enter]…", " [enter] …", " [enter] […"]) {
      expect(answeredLine({ sent: `${"x".repeat(500)}${cut}` })).toEqual({ words: "x".repeat(500) });
    }
    expect(answeredLine({ sent: "[down] [enter]" })).toEqual({ answer: "chose" });
    expect(answeredLine({ sent: "[enter] [down]" })).toEqual({ answer: "chose" });
    expect(answeredLine({ sent: "[enter] …" })).toEqual({ answer: "chose" });
    expect(answeredLine({ sent: "[down]…" })).toEqual({ answer: "chose" });
    expect(answeredLine({ sent: "[esc]" })).toEqual({ answer: "refused" });
    expect(answeredLine({ sent: "[down] [ctrl-c]" })).toEqual({ answer: "refused" });
    expect(answeredLine({ sent: "[down] [up]" })).toBeNull();
  });
});
