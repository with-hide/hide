import { describe, expect, it } from "vitest";
import { threadLines, type AcpSessionUpdate, type DeskSessionRef, type ThreadHidePart, type ThreadLine } from "../../desk";
import { conversationPhase, conversationRows, conversationTurns, runCounts, withNewWords, type ConversationRow } from "./rows";

const say = (kind: "user_message_chunk" | "agent_message_chunk", words: string, id = words): AcpSessionUpdate => ({ sessionUpdate: kind, messageId: id, content: { type: "text", text: words } });
const run = (id: string, command: string, status: "completed" | "failed" | "in_progress" = "completed"): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, title: command, kind: "execute", status, rawInput: { command } });
const read = (id: string, path: string): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, title: `Read ${path}`, kind: "read", status: "completed", locations: [{ path }] });
const edit = (id: string, path: string, newText: string): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, title: `Write ${path}`, kind: "edit", status: "completed", content: [{ type: "diff", path, newText }] });
const peer: DeskSessionRef = { name: "m110-mini-journey", mark: "going", agent_kind: "claude", pane_id: "w1:p2" };

/** What the rows draw, as a reader names them: the words, the gray lines' counts, the bands and the foot. */
function shape(rows: readonly ConversationRow[]): string[] {
  return rows.map((row) => {
    switch (row.kind) {
      case "user":
        return `user:${row.line.text}`;
      case "text":
      case "progress":
        return `${row.kind}:${row.line.text}`;
      case "run":
        return `run:${row.run.lines.map((line) => line.id).join(",")}${row.open ? ":open" : ""}`;
      case "letter":
        return `letter:${row.letter.direction}:${row.letter.kind ?? "-"}:${row.letter.first}${row.open ? ":open" : ""}`;
      case "notices":
        return `notices:${row.notices.map((notice) => `${notice.kind ?? "-"}:${notice.first}${notice.open ? ":open" : ""}`).join("|")}${row.open ? ":open" : ""}`;
      case "end":
        return `end:${row.end.session.name}:${row.end.stopped ? "stopped" : "done"}:${row.end.reason ?? "-"}`;
      case "question":
        return `question:${row.line.questions.map((question) => `${question.text}=${question.answer ?? "?"}`).join("|")}`;
      case "foot":
        return `foot:${row.live?.id ?? "-"}`;
      case "background":
        return `background:${row.line.end.kind}:${row.line.end.result}${row.open ? ":open" : ""}`;
      case "compaction":
        return `compaction:${row.line.atMs ?? "-"}`;
      case "turn_end":
        return `turn_end:${row.line.reason}:${row.workedMs ?? "-"}`;
      default:
        return row.kind;
    }
  });
}

const rowsOf = (updates: AcpSessionUpdate[], parts: Record<string, ThreadHidePart> = {}, options: Partial<Parameters<typeof conversationRows>[1]> = {}) =>
  conversationRows(conversationTurns(threadLines(updates, parts)), { working: false, open: new Set(), handed: false, foot: false, fold: false, ...options });

const sent = (words: string, atMs: number): AcpSessionUpdate => ({ sessionUpdate: "user_message_chunk", messageId: words, content: { type: "text", text: words }, _meta: { hide: { at_ms: atMs } } });
const cut = (id: string, reason: "interrupted" | "error" | "limit", atMs?: number): AcpSessionUpdate => ({ sessionUpdate: "tool_call_update", toolCallId: `turn_end:${id}`, _meta: { hide: { ...(atMs === undefined ? {} : { at_ms: atMs }), turn_end: { reason } } } });

describe("a turn's end (operator 2026-12-06)", () => {
  // An older computer or device sends the stop as the agent's words marked `interrupted` (with-hide/hide#3676 review S1).
  it("reads an older computer's interrupted mark as the turn's end, never as the operator's message", () => {
    const old: AcpSessionUpdate = { sessionUpdate: "user_message_chunk", content: { type: "text", text: "[Request interrupted by user]" }, _meta: { hide: { origin: "interrupted", at_ms: 4_000 } } };
    expect(shape(rowsOf([sent("멈춰 봐", 1_000), run("c1", "ls"), old]))).toEqual(["user:멈춰 봐", "run:c1", "turn_end:interrupted:3000"]);
  });

  // A wake starts new work, so the end before it stands; only an error or a limit the agent went straight on after was
  // retried (with-hide/hide#3676 review O1, M1).
  it("keeps an end a wake followed, and the operator's stop whatever follows it, and drops only an error the agent went straight on after", () => {
    const woke = (id: string): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: `bg:${id}`, title: "Build", kind: "execute", status: "completed", _meta: { hide: { at_ms: 50_000, background_end: { kind: "command", result: "completed", exit_code: 0, description: "Build" } as never } } });
    const stopWake = [sent("빌드", 1_000), run("c1", "pnpm build"), cut("t1", "interrupted", 5_000), woke("w1"), say("agent_message_chunk", "빌드가 끝났어요")];
    expect(shape(rowsOf(stopWake))).toEqual(["user:빌드", "run:c1", "turn_end:interrupted:4000", "background:command:completed", "text:빌드가 끝났어요"]);
    const limitWake = [sent("빌드", 1_000), run("c1", "pnpm build"), cut("t1", "limit", 5_000), woke("w1"), say("agent_message_chunk", "빌드가 끝났어요")];
    expect(shape(rowsOf(limitWake))).toEqual(["user:빌드", "run:c1", "turn_end:limit:4000", "background:command:completed", "text:빌드가 끝났어요"]);
    const stopThenWords = [sent("빌드", 1_000), cut("t1", "interrupted", 5_000), say("agent_message_chunk", "멈췄어요")];
    expect(shape(rowsOf(stopThenWords))).toEqual(["user:빌드", "turn_end:interrupted:4000", "text:멈췄어요"]);
    const errorTwice = [sent("빌드", 1_000), cut("t1", "error", 2_000), say("agent_message_chunk", "다시 해 볼게요"), cut("t2", "error", 9_000)];
    expect(shape(rowsOf(errorTwice))).toEqual(["user:빌드", "text:다시 해 볼게요", "turn_end:error:8000"]);
  });

  it("waits with an error or a limit while the session still works, and draws the operator's stop at once", () => {
    const failing = [sent("빌드", 1_000), run("c1", "pnpm build"), cut("t1", "error", 5_000)];
    expect(shape(rowsOf(failing, {}, { working: true }))).toEqual(["user:빌드", "run:c1"]);
    expect(shape(rowsOf(failing))).toEqual(["user:빌드", "run:c1", "turn_end:error:4000"]);
    const stopped = [sent("빌드", 1_000), run("c1", "pnpm build"), cut("t1", "interrupted", 5_000)];
    expect(shape(rowsOf(stopped, {}, { working: true }))).toEqual(["user:빌드", "run:c1", "turn_end:interrupted:4000"]);
  });

  it("runs no call of a turn cut short any more, whatever the record left it as, so it is never the live call", () => {
    const rows = rowsOf([sent("멈춰 봐", 1_000), run("c1", "sleep 150", "in_progress"), cut("t1", "interrupted", 9_000)], {}, { working: true, foot: true });
    const stopped = rows.find((row) => row.kind === "run")!;
    expect(stopped.kind === "run" && stopped.run.lines.map((line) => line.kind === "tool" && [line.status, line.cut])).toEqual([["in_progress", true]]);
    expect(rows.find((row) => row.kind === "foot")).toMatchObject({ live: null });
  });

  it("stands once at the end of its turn, with how long the turn ran, and not where the agent went on", () => {
    const updates = [
      sent("PR 정리해 줘", 1_000),
      run("c1", "gh pr list"),
      say("agent_message_chunk", "PR 목록을 읽고 있어요"),
      cut("t1", "limit", 241_000),
      // A refusal the agent retried in the same turn is no end: it went on after it.
      sent("다시", 300_000),
      cut("t2", "error", 302_000),
      say("agent_message_chunk", "다 했어요"),
      // An end whose record says no time says no time.
      sent("또", 400_000),
      cut("t3", "interrupted"),
    ];
    expect(shape(rowsOf(updates))).toEqual([
      "user:PR 정리해 줘", "run:c1", "text:PR 목록을 읽고 있어요", "turn_end:limit:240000",
      "user:다시", "text:다 했어요",
      "user:또", "turn_end:interrupted:-",
    ]);
  });
});

describe("a conversation's rows (mockup v3 section 2)", () => {
  it("shows words before a new tool on the rail, followed by the closing reply", () => {
    const rows = rowsOf([
      say("user_message_chunk", "교육 자료 계획 세워 줘"),
      say("agent_message_chunk", "repl로 Drive를 읽을게요."),
      run("c1", "aside repl a", "failed"),
      read("r1", "presentation/AGENTS.md"),
      say("agent_message_chunk", "입문반 파일을 찾았어요."),
      run("c2", "aside repl b"),
      run("c3", "aside repl c"),
      say("agent_message_chunk", "구성안 초안을 썼어요."),
      { sessionUpdate: "tool_call_update", toolCallId: "c3", status: "completed" },
    ]);
    expect(shape(rows)).toEqual(["user:교육 자료 계획 세워 줘", "progress:repl로 Drive를 읽을게요.", "run:c1,r1", "progress:입문반 파일을 찾았어요.", "run:c2,c3", "text:구성안 초안을 썼어요."]);
  });

  it("keeps a turn's summary in view when the turn ended by asking its own question, and the question with its answer", () => {
    const rows = rowsOf([
      say("user_message_chunk", "계획 세워 줘"),
      run("c1", "ls"),
      say("agent_message_chunk", "구성안 초안을 쓰고 열었어요. 먼저 정할 게 하나 있어요."),
      { sessionUpdate: "tool_call", toolCallId: "q1", title: "AskUserQuestion", kind: "other", status: "pending", _meta: { hide: { question: [{ text: "어느 폴더에 둘까요?", choices: ["새 폴더", "기존 폴더"] }] } } },
      { sessionUpdate: "tool_call_update", toolCallId: "q1", status: "completed", _meta: { hide: { answers: ["새 폴더"] } } },
    ]);
    expect(shape(rows)).toEqual(["user:계획 세워 줘", "run:c1", "progress:구성안 초안을 쓰고 열었어요. 먼저 정할 게 하나 있어요.", "question:어느 폴더에 둘까요?=새 폴더"]);
  });

  it("opens a run in place as one row, which draws its own list", () => {
    const updates = [say("agent_message_chunk", "볼게요"), run("c1", "ls"), run("c2", "pwd"), say("agent_message_chunk", "끝")];
    const folded = rowsOf(updates);
    const key = folded.find((row) => row.kind === "run")!.key;
    expect(shape(rowsOf(updates, {}, { open: new Set([key]) }))).toEqual(["progress:볼게요", "run:c1,c2:open", "text:끝"]);
  });
});

describe("a running turn (mockup v3 section 1)", () => {
  const updates = [say("user_message_chunk", "찾아 줘"), say("agent_message_chunk", "상위 폴더로 들어가 볼게요."), run("c1", "ls"), run("c2", "cat a"), run("c3", "aside repl x", "in_progress")];

  it("keeps the finished calls in the gray line and moves the call still running under the owl, once", () => {
    expect(shape(rowsOf(updates, {}, { working: true, foot: true }))).toEqual(["user:찾아 줘", "progress:상위 폴더로 들어가 볼게요.", "run:c1,c2", "foot:c3"]);
  });

  it("draws no gray line while the only call of the run still runs, and no live line once the session rests", () => {
    expect(shape(rowsOf([say("agent_message_chunk", "볼게요"), run("c1", "ls", "in_progress")], {}, { working: true, foot: true }))).toEqual(["progress:볼게요", "foot:c1"]);
    expect(shape(rowsOf(updates, {}, { working: false, foot: true }))).toEqual(["user:찾아 줘", "progress:상위 폴더로 들어가 볼게요.", "run:c1,c2,c3", "foot:-"]);
  });

  it("says what the session does now from its newest line", () => {
    const phase = (more: AcpSessionUpdate[]) => conversationPhase(conversationTurns(threadLines([say("user_message_chunk", "해 줘"), ...more])).at(-1));
    expect(phase([])).toBe("thinking");
    expect(phase([read("r", "a.ts")])).toBe("files");
    expect(phase([edit("e", "a.ts", "x")])).toBe("editing");
    expect(phase([run("c", "ls", "in_progress")])).toBe("other");
    expect(phase([run("c", "ls"), say("agent_message_chunk", "다 했어요")])).toBe("answering");
  });
});

describe("letters (mockup v3 section 5)", () => {
  it("draws every letter as its own band, sent and received alike, with its kind and first line", () => {
    const sent = (body: string): ThreadHidePart => ({ kind: "letter", peer, body, letterKind: "request", target: `letter:${peer.pane_id}` });
    const rows = rowsOf(
      [
        say("agent_message_chunk", "한 곳만 더 막으라고 할게요."),
        run("l1", "hide letter send m110 --kind request"),
        run("l2", "hide letter send m110 --kind request"),
        run("c1", "ls"),
        { sessionUpdate: "user_message_chunk", messageId: "b", content: { type: "text", text: "🦉 m110-mini-journey 답장: 1) 지웠어요 · hide inbox" }, _meta: { hide: { origin: "letter", from: "m110-mini-journey", kind: "reply", summary: "1) 지웠어요" } } },
        say("agent_message_chunk", "확인했어요."),
      ],
      { l1: sent("실행 부분 맨 앞에서도 확인해 주세요.\n둘째 줄"), l2: sent("하나 더요") },
    );
    expect(shape(rows)).toEqual(["progress:한 곳만 더 막으라고 할게요.", "letter:sent:request:실행 부분 맨 앞에서도 확인해 주세요.", "letter:sent:request:하나 더요", "run:c1", "letter:received:reply:1) 지웠어요", "text:확인했어요."]);
    const band = rows.find((row) => row.kind === "letter" && row.letter.direction === "sent")!;
    expect(band.kind === "letter" && band.letter.text).toBe("실행 부분 맨 앞에서도 확인해 주세요.\n둘째 줄");
  });

  // Operator decision 2026-12-03: Hide's own ring for a delegated session that ended without a word is that end's
  // line, with the session the screen knows by the name the ring wrote; a letter of the same shape from a session is
  // still its band.
  it("draws Hide's ring for a session's end as that end's line, not a letter's band", () => {
    const known: DeskSessionRef = { name: "fix-login", mark: null, agent_kind: "claude", pane_id: "w1:p2" };
    const ring = (from: string, notice?: { name: string; stopped: boolean; reason: string | null }): AcpSessionUpdate => ({ sessionUpdate: "user_message_chunk", messageId: from, content: { type: "text", text: `🦉 ${from} 진행: ■ fix-login (error) · hide inbox` }, _meta: { hide: { origin: "letter", from, kind: "progress", summary: "■ fix-login (error)", notice } } });
    const turns = conversationTurns(threadLines([ring("Hide", { name: "fix-login", stopped: true, reason: "error" }), say("agent_message_chunk", "화면을 볼게요."), ring("lead")], {}, (name) => (name === known.name ? known : { name, mark: null, agent_kind: null })));
    const rows = conversationRows(turns, { working: false, open: new Set(), handed: false, foot: false, fold: false });
    expect(shape(rows)).toEqual(["end:fix-login:stopped:error", "text:화면을 볼게요.", "letter:received:progress:■ fix-login (error)"]);
    expect(rows[0]?.kind === "end" && rows[0].end.session).toBe(known);
  });

  it("opens a letter in place by its key", () => {
    const updates: AcpSessionUpdate[] = [{ sessionUpdate: "user_message_chunk", messageId: "b", content: { type: "text", text: "끝났어요\n자세히는" }, _meta: { hide: { origin: "letter", from: "lead", kind: "report" } } }];
    const key = rowsOf(updates)[0]!.key;
    expect(shape(rowsOf(updates, {}, { open: new Set([key]) }))).toEqual(["letter:received:report:끝났어요:open"]);
  });
});

describe("a run's counts by kind (mockup v3 section 4)", () => {
  it("counts commands, failures, files read and changed each once, with the lines changed", () => {
    const lines = threadLines([run("c1", "ls"), run("c2", "x", "failed"), read("r1", "a.md"), read("r2", "a.md"), edit("e1", "plan.md", "a\nb\nc"), edit("e2", "plan.md", "a\nb\nc\nd"), { sessionUpdate: "tool_call", toolCallId: "s", title: "grep x", kind: "search", status: "completed" }]);
    expect(runCounts(lines)).toEqual({ commands: 2, failed: 1, read: 1, searched: 1, fetched: 0, edited: 1, added: 7, removed: 0, other: 0, thoughts: 0 });
  });
});

describe("rows that keep their place", () => {
  // Before, a run's and a sent letter's key began with the turn's, which moved to the user message when the page before
  // was read, so an opened gray line or letter folded again and lost its scroll anchor; now each is keyed by its own
  // first line's place in its record.
  it("keeps an opened run and an opened sent letter open when the page holding their turn's message is read", () => {
    const letter: ThreadHidePart = { kind: "letter", peer, body: "노트 봐 줘", letterKind: "request", target: `letter:${peer.pane_id}` };
    const older: AcpSessionUpdate[] = [say("user_message_chunk", "노트 정리해 줘")];
    const tail: AcpSessionUpdate[] = [say("agent_message_chunk", "읽을게요."), run("c1", "ls"), { sessionUpdate: "tool_call", toolCallId: "l1", title: "hide letter send", kind: "execute", status: "completed", rawInput: { command: "hide letter send w1:p2" } }];
    const parts = { l1: letter };
    const rows = (updates: AcpSessionUpdate[], ids: string[], open: Set<string>) =>
      conversationRows(conversationTurns(threadLines(updates, parts, undefined, ids)), { working: false, open, handed: false, foot: false, fold: false });
    const tailIds = tail.map((_, at) => `r1@100:${at}`);
    const first = rows(tail, tailIds, new Set());
    const keys = first.filter((row) => row.kind === "run" || row.kind === "letter").map((row) => row.key);
    expect(keys).toHaveLength(2);
    const joined = rows([...older, ...tail], [...older.map((_, at) => `r1@0:${at}`), ...tailIds], new Set(keys));
    expect(shape(joined)).toEqual(["user:노트 정리해 줘", "progress:읽을게요.", "run:c1:open", "letter:sent:request:노트 봐 줘:open"]);
    expect(joined.filter((row) => row.kind === "run" || row.kind === "letter").map((row) => row.key)).toEqual(keys);
  });

  // A run the visible page starts with grows at its start when the page before ends with a call: its key moves to that
  // call's, but it stays open by the key it was opened with, and answers to it so a reading place held there follows.
  it("keeps a run open, and known by its old key, when the page before adds calls at its start", () => {
    const rows = (updates: AcpSessionUpdate[], ids: string[], open: Set<string>) =>
      conversationRows(conversationTurns(threadLines(updates, {}, undefined, ids)), { working: false, open, handed: false, foot: false, fold: false });
    const older: AcpSessionUpdate[] = [say("user_message_chunk", "고쳐 줘"), run("a", "rg old")];
    const tail: AcpSessionUpdate[] = [run("b", "pnpm test"), say("agent_message_chunk", "고쳤어요.")];
    const tailIds = tail.map((_, at) => `r1@100:${at}`);
    const before = rows(tail, tailIds, new Set()).find((row) => row.kind === "run")!;
    const joined = rows([...older, ...tail], [...older.map((_, at) => `r1@0:${at}`), ...tailIds], new Set([before.key]));
    expect(shape(joined)).toEqual(["user:고쳐 줘", "run:a,b:open", "text:고쳤어요."]);
    const run_ = joined.find((row) => row.kind === "run")!;
    expect(run_.key).not.toBe(before.key);
    expect(run_.aliases).toContain(before.key);
  });

  // Before, the live call was looked for only as the last call of the turn's last item, so a call still running after
  // a later call ended, or under the words written since, hid in its folded run with the owl over nothing.
  it("lifts the newest running call out of its run wherever it stands in the running turn", () => {
    const working = { working: true, foot: true };
    const parallel = rowsOf([say("user_message_chunk", "둘 다 돌려 줘"), run("a", "pnpm test", "in_progress"), run("b", "pnpm lint")], {}, working);
    expect(shape(parallel)).toEqual(["user:둘 다 돌려 줘", "run:b", "foot:a"]);
    const wordsAfter = rowsOf([say("user_message_chunk", "테스트 돌려 줘"), run("a", "pnpm test", "in_progress"), say("agent_message_chunk", "도는 동안 문서를 볼게요.")], {}, working);
    expect(shape(wordsAfter)).toEqual(["user:테스트 돌려 줘", "text:도는 동안 문서를 볼게요.", "foot:a"]);
  });
});

describe("answers on a later page", () => {
  // Before, a question call that ended one page lost the answers its next page held, and read as unanswered once the
  // pages were joined; now the later page's answers come keyed and are laid on the questions the call asked.
  it("lays answers a later page keyed by id, words or place on the questions, and keeps each earlier answer", () => {
    const asked: AcpSessionUpdate = { sessionUpdate: "tool_call", toolCallId: "q1", title: "ask", kind: "other", status: "pending", _meta: { hide: { question: [
      { text: "같은 말", choices: ["a"], id: "k1" },
      { text: "같은 말", choices: ["a"], id: "k2" },
      { text: "어느 폴더?", choices: ["새", "기존"] },
      { text: "몇 개?", choices: ["1", "2"] },
    ] } } };
    const later: AcpSessionUpdate[] = [
      { sessionUpdate: "tool_call_update", toolCallId: "q1", status: "completed", _meta: { hide: { answered: [{ id: "k2", answer: "둘째" }, { text: "어느 폴더?", answer: "새" }] } } },
      { sessionUpdate: "tool_call_update", toolCallId: "q1", _meta: { hide: { answered: [{ index: 3, answer: "2" }] } } },
      { sessionUpdate: "tool_call_update", toolCallId: "q1", _meta: { hide: { answered: [{ id: "nobody", answer: "x" }] } } },
    ];
    const rows = rowsOf([say("user_message_chunk", "물어봐"), asked, ...later, { sessionUpdate: "tool_call_update", toolCallId: "q1", _meta: { hide: { answered: [{ only: true, answer: "전부" }] } } }]);
    // "The one answer" (Grok's) names no question, so a call that asked several takes nothing from it.
    expect(shape(rows)).toEqual(["user:물어봐", "question:같은 말=?|같은 말=둘째|어느 폴더?=새|몇 개?=2"]);
    const one: AcpSessionUpdate = { sessionUpdate: "tool_call", toolCallId: "g1", title: "ask_user_question", kind: "other", status: "pending", _meta: { hide: { question: [{ text: "배포 대상을 골라주세요", choices: ["미리보기", "운영"] }] } } };
    const grok = rowsOf([say("user_message_chunk", "배포해 줘"), one, { sessionUpdate: "tool_call_update", toolCallId: "g1", status: "completed", _meta: { hide: { answered: [{ only: true, answer: "미리보기" }] } } }]);
    expect(shape(grok)).toEqual(["user:배포해 줘", "question:배포 대상을 골라주세요=미리보기"]);
  });
});

describe("where background work ended (the background end mockup, option A)", () => {
  // Before, Claude Code's notice that a background command ended was dropped as injected text, and the agent's next
  // words followed with nothing to say why it woke; now the reader's end stands as its own row at that place.
  const started: AcpSessionUpdate = { sessionUpdate: "tool_call", toolCallId: "c1", title: "pnpm build", kind: "execute", status: "completed", rawInput: { command: "pnpm build", run_in_background: true }, _meta: { hide: { at_ms: 1_000 } } };
  const ended = (hide: Record<string, unknown>, at = 185_000): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: "bg:t1", title: "Build", kind: "execute", status: "failed", _meta: { hide: { at_ms: at, background_end: { kind: "command", result: "failed", ...hide } as never } } });

  it("draws the end as its own row right above the agent's next words, never counted in the run beside it", () => {
    const rows = rowsOf([say("user_message_chunk", "빌드해 줘"), started, say("agent_message_chunk", "기다릴게요."), ended({ exit_code: 1, description: "Build", call: "c1" }), say("agent_message_chunk", "빌드가 실패했어요.")]);
    expect(shape(rows)).toEqual(["user:빌드해 줘", "run:c1", "text:기다릴게요.", "background:command:failed", "text:빌드가 실패했어요."]);
    const run = rows.find((row) => row.kind === "run");
    expect(run?.kind === "run" && run.run.counts).toMatchObject({ commands: 1, failed: 0 });
  });

  it("names the starting call's command and how long it ran, from the record's own time when it has one", () => {
    const line = (updates: AcpSessionUpdate[]) => threadLines(updates).find((one) => one.kind === "background");
    expect(line([started, ended({ call: "c1" })])).toMatchObject({ command: "pnpm build", durationMs: 184_000 });
    expect(line([started, ended({ call: "c1", duration_ms: 5_000 })])).toMatchObject({ durationMs: 5_000 });
    // A start the thread does not hold (an older page, or none at all) leaves both unsaid, never guessed.
    expect(line([ended({ call: "c1" })])).toMatchObject({ command: null, durationMs: null });
  });

  it("takes what an end leaves out from where its work started, however far back that start was read, and only once", () => {
    // The start is an update of the end's own `bg:` id, which a reader sends at the record that says it started; the
    // pages a thread holds are one list here, so the start may come from a page read in long before the end's.
    const start = (hide: Record<string, unknown>, at = 1_000): AcpSessionUpdate => ({ sessionUpdate: "tool_call_update", toolCallId: "bg:t1", _meta: { hide: { at_ms: at, background_start: hide as never } } });
    const bare = (hide: Record<string, unknown>, at = 185_000): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: "bg:t1", title: "", kind: "other", status: "completed", _meta: { hide: { at_ms: at, background_end: hide as never } } });
    const lines = (updates: AcpSessionUpdate[]) => threadLines(updates).filter((one): one is Extract<ThreadLine, { kind: "background" }> => one.kind === "background");
    const page = [started, say("agent_message_chunk", "뒤에서 돌려요."), start({ kind: "command", description: "Build the candidate", call: "c1" })];
    expect(lines([...page, say("agent_message_chunk", "다음 턴"), bare({ result: "failed", exit_code: 3 })])).toMatchObject([
      { end: { kind: "command", result: "failed", exit_code: 3, description: "Build the candidate", call: "c1" }, command: "pnpm build", durationMs: 184_000 },
    ]);
    // With no call held, the length runs from the start's own record.
    expect(lines([start({ kind: "subagent", description: "Reply ready" }, 4_000), bare({ result: "ended" }, 9_500)])).toMatchObject([{ end: { kind: "subagent", description: "Reply ready" }, command: null, durationMs: 5_500 }]);
    // A task that ends again (a subagent continued) takes no spent start: the second end says only its own record.
    const twice = lines([...page, bare({ kind: "command", result: "ended" }), bare({ kind: "command", result: "ended" }, 300_000)]);
    expect(twice.map((line) => [line.end.description ?? null, line.durationMs])).toEqual([["Build the candidate", 184_000], [null, null]]);
    // An end that does not say its kind waits for the page that holds its start; with it, it takes the start's.
    expect(lines([bare({ result: "stopped" })])).toEqual([]);
    expect(lines([start({ kind: "command", description: "sleep 90" }), bare({ result: "stopped" })])).toMatchObject([{ end: { kind: "command", result: "stopped", description: "sleep 90" } }]);
    // A start is never drawn, nor any other update of a `bg:` id that holds no end.
    expect(threadLines([start({ kind: "command" }), { sessionUpdate: "tool_call_update", toolCallId: "bg:t9", status: "completed" }])).toEqual([]);
  });

  it("draws a stop its agent made and was then told of again as one line, and a later stop of the same work as its own", () => {
    // Claude Code 2.1.358's records of a subagent its agent stopped: the stop's result, then a notification of it.
    const start: AcpSessionUpdate = { sessionUpdate: "tool_call_update", toolCallId: "bg:a1", _meta: { hide: { at_ms: 1_000, background_start: { kind: "subagent", call: "c1" } } } };
    const stop = (at: number, hide: Record<string, unknown> = {}, content?: string): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: "bg:a1", title: "", kind: "think", status: "completed", content: content ? [{ type: "content", content: { type: "text", text: content } }] : [], _meta: { hide: { at_ms: at, background_end: { kind: "subagent", result: "stopped", description: "Review", ...hide } as never } } });
    const told = stop(13_006, { call: "c1", tool_uses: 6 }, "Half done.");
    const lines = (updates: AcpSessionUpdate[]) => threadLines(updates).filter((one): one is Extract<ThreadLine, { kind: "background" }> => one.kind === "background");
    const once = lines([started, start, stop(13_000), say("agent_message_chunk", "멈췄어요."), told]);
    expect(once).toMatchObject([{ at: "u2", end: { kind: "subagent", result: "stopped", description: "Review", tool_uses: 6 }, durationMs: 12_000, output: "Half done." }]);
    // Continued with a message (the call c2) and stopped again: one more line, whether its agent stopped it and it was
    // told of again, or the operator did and the notice alone says so.
    expect(lines([started, start, stop(13_000), told, stop(60_000), stop(60_006, { call: "c2" })])).toHaveLength(2);
    expect(lines([started, start, stop(13_000), stop(60_000, { call: "c2" })])).toHaveLength(2);
    // An end by itself after the stop is no telling of it.
    expect(lines([started, start, stop(13_000), stop(60_000, { result: "ended", call: "c1" })]).map((line) => line.end.result)).toEqual(["stopped", "ended"]);
  });

  it("says a subagent's handed-back text was cut where the thread's text cap cut it", () => {
    const update: AcpSessionUpdate = { sessionUpdate: "tool_call", toolCallId: "bg:a1", title: "", kind: "think", status: "completed", content: [{ type: "content", content: { type: "text", text: "긴 답", _meta: { hide: { truncated: true } } } }], _meta: { hide: { background_end: { kind: "subagent", result: "ended" } } } };
    expect(threadLines([update]).find((one) => one.kind === "background")).toMatchObject({ output: "긴 답", cut: true });
  });

  it("opens in place by its own key, which the next page's records do not move", () => {
    const updates = [started, ended({ call: "c1" }), say("agent_message_chunk", "다음")];
    const key = rowsOf(updates).find((row) => row.kind === "background")!.key;
    expect(shape(rowsOf(updates, {}, { open: new Set([key]) }))).toContain("background:command:failed:open");
  });
});

describe("where the agent compacted its conversation (operator 2026-12-04)", () => {
  const compacted = (at: number): AcpSessionUpdate => ({ sessionUpdate: "tool_call_update", toolCallId: `compaction:${at}`, _meta: { hide: { at_ms: at, compaction: true } } });
  const before = [say("user_message_chunk", "로그인 고쳐 줘"), run("c1", "pnpm test"), say("agent_message_chunk", "테스트가 실패해요.")];

  it("draws one divider where it compacted, after the messages it kept as they were and never counted in a run", () => {
    const rows = rowsOf([...before, compacted(5_000), run("c2", "pnpm test"), say("agent_message_chunk", "고쳤어요.")]);
    expect(shape(rows)).toEqual(["user:로그인 고쳐 줘", "run:c1", "text:테스트가 실패해요.", "compaction:5000", "run:c2", "text:고쳤어요."]);
    expect(shape(rows).slice(0, 3)).toEqual(shape(rowsOf(before)));
  });

  it("keeps its key when the page before it is read", () => {
    const page = [...before, compacted(5_000)];
    const ids = ["r@9:0", "r@9:1", "r@9:2", "r@9:3"];
    const key = (updates: AcpSessionUpdate[], named: string[]) => conversationRows(conversationTurns(threadLines(updates, {}, undefined, named)), { working: false, open: new Set(), handed: false, foot: false }).find((row) => row.kind === "compaction")!.key;
    expect(key([say("user_message_chunk", "옛 요청"), ...page], ["r@0:0", ...ids])).toBe(key(page, ids));
  });

  it("is an update of no call, so a screen that does not know the mark draws nothing more for it", () => {
    // An older window or phone reads the update without the mark's meaning: an update of a call it never saw.
    const unknown: AcpSessionUpdate = { sessionUpdate: "tool_call_update", toolCallId: "compaction:5000", _meta: { hide: { at_ms: 5_000 } } };
    expect(threadLines([...before, unknown])).toEqual(threadLines(before));
  });
});

// Operator 2026-12-06 (mission-135 hide-notice): what Hide itself sends a session is its own log line, never a speaker's
// message; notices one after another with nothing between fold into one line.
describe("Hide's own notices", () => {
  const ring = (id: string, kind: "progress" | "request" | "report", summary: string, from = "Hide"): AcpSessionUpdate => ({ sessionUpdate: "user_message_chunk", messageId: id, content: { type: "text", text: `🦉 ${from} ${kind}: ${summary} · hide inbox` }, _meta: { hide: { origin: "letter", from, kind, summary, at_ms: Number(id.slice(1)) * 60_000 } } });

  it("draws one notice as its line, with its line of text and its time, and the agent's answer after it", () => {
    const rows = rowsOf([ring("n1", "progress", "PR 4120 is in main"), say("agent_message_chunk", "확인했어요.")]);
    expect(shape(rows)).toEqual(["notices:progress:PR 4120 is in main", "text:확인했어요."]);
    const notices = rows[0]!.kind === "notices" ? rows[0]!.notices : [];
    expect(notices[0]).toMatchObject({ text: "PR 4120 is in main", at: 60_000 });
  });

  it("folds notices with nothing between into one line, and keeps two apart that an answer stands between", () => {
    const updates = [ring("n1", "progress", "a"), say("agent_message_chunk", "네"), ring("n2", "progress", "b"), ring("n3", "request", "c"), ring("n4", "report", "d"), say("agent_message_chunk", "다 봤어요")];
    expect(shape(rowsOf(updates))).toEqual(["notices:progress:a", "text:네", "notices:progress:b|request:c|report:d", "text:다 봤어요"]);
  });

  it("unfolds a run by any of its notices' run keys, and a notice's whole text by its own key", () => {
    const updates = [ring("n2", "progress", "b"), ring("n3", "request", "c")];
    const [run] = rowsOf(updates);
    expect(run!.kind === "notices" && run!.open).toBe(false);
    const unfolded = rowsOf(updates, {}, { open: new Set([run!.aliases!.at(-1)!]) });
    expect(shape(unfolded)).toEqual(["notices:progress:b|request:c:open"]);
    const firstKey = run!.kind === "notices" ? run!.notices[0]!.key : "";
    expect(shape(rowsOf(updates, {}, { open: new Set([firstKey]) }))).toEqual(["notices:progress:b:open|request:c"]);
  });

  it("leaves Hide's end of a session its end's line and another session's letter its band", () => {
    const end = { ...ring("n1", "progress", "✓ fix-login"), _meta: { hide: { origin: "letter", from: "Hide", kind: "progress", summary: "✓ fix-login", notice: { name: "fix-login", stopped: false, reason: null } } } } as AcpSessionUpdate;
    expect(shape(rowsOf([end, ring("n2", "progress", "b", "lead"), ring("n3", "progress", "c")]))).toEqual(["end:fix-login:done:-", "letter:received:progress:b", "notices:progress:c"]);
  });
});

// Doop frame dqk_SRhC8M (operator 2026-12-18): while it works a turn's steps share one rail, the calls after words hung
// under them; once it rests they fold into one line over its answer.
describe("a turn's steps on one rail", () => {
  const updates = [say("user_message_chunk", "정리해 줘", "u"), run("c1", "ls"), say("agent_message_chunk", "페이지를 찾습니다.", "p"), run("c2", "pwd"), run("c3", "rg x"), say("agent_message_chunk", "끝났어요.", "t")];
  const rowsFor = (options: { working: boolean; open?: Set<string> }) => conversationRows(conversationTurns(threadLines(updates)), { open: new Set(), handed: false, foot: options.working, ...options });
  const steps = (rows: readonly ConversationRow[]) => rows.map((row) => (row.kind === "run" ? `run:${row.run.lines.length}${row.under ? ":under" : ""}${row.now ? ":now" : ""}${row.bare ? ":bare" : ""}` : row.kind === "progress" ? `progress${row.now ? ":now" : ""}` : row.kind === "trail" ? `trail:${row.summary.counts.commands}${row.open ? ":open" : ""}` : row.kind));

  it("hangs the calls after words under them, and marks the newest step while the turn works", () => {
    expect(steps(rowsFor({ working: true }))).toEqual(["user", "run:1", "progress", "run:2:under:now", "text", "foot"]);
  });

  it("draws a working turn's one step with no rail, its line alone, and the working line off the rail under it", () => {
    const one = conversationRows(conversationTurns(threadLines([say("user_message_chunk", "봐 줘", "u"), run("c1", "ls", "in_progress"), run("c2", "pwd")])), { working: true, open: new Set(), handed: false, foot: true });
    expect(steps(one)).toEqual(["user", "run:1:bare", "foot"]);
  });

  it("folds a finished turn's steps into one line over its answer, which opens to them", () => {
    const folded = rowsFor({ working: false });
    expect(steps(folded)).toEqual(["user", "trail:3", "text"]);
    const trail = folded.find((row) => row.kind === "trail")!;
    expect(steps(rowsFor({ working: false, open: new Set([trail.key]) }))).toEqual(["user", "trail:3:open", "run:1", "progress", "run:2:under", "text"]);
  });

  it("leaves a finished turn's one run standing as its one line, off the rail", () => {
    const one = conversationRows(conversationTurns(threadLines([say("user_message_chunk", "봐 줘", "u"), run("c1", "ls"), say("agent_message_chunk", "끝.", "t")])), { working: false, open: new Set(), handed: false, foot: false });
    expect(steps(one)).toEqual(["user", "run:1:bare", "text"]);
  });
});

describe("a copy whose last turn had not ended (the phone)", () => {
  it("keeps that turn's words unfolded with no step running, and folds the turns before it", () => {
    const talk = [say("user_message_chunk", "하나"), say("agent_message_chunk", "볼게요"), run("c1", "ls"), say("agent_message_chunk", "됐어요"), say("user_message_chunk", "둘"), say("agent_message_chunk", "고칠게요"), run("c2", "ls"), say("agent_message_chunk", "돌립니다"), run("c3", "ls")];
    const rows = rowsOf(talk, {}, { fold: true, unfinished: true });
    expect(shape(rows)).toEqual(["user:하나", "trail", "text:됐어요", "user:둘", "progress:고칠게요", "run:c2", "progress:돌립니다", "run:c3"]);
    expect(rows.some((row) => (row.kind === "run" || row.kind === "progress") && row.now)).toBe(false);
  });
  it("keeps them so under words said here since, which are on their way", () => {
    const lines: ThreadLine[] = [...threadLines([say("user_message_chunk", "둘"), say("agent_message_chunk", "고칠게요"), run("c2", "ls"), say("agent_message_chunk", "돌립니다")]), { kind: "user", id: "sent:1", message: null, text: "하나 더", images: [], origin: "operator", peer: null, letterKind: null, summary: null, end: null, atMs: 1, sending: true }];
    expect(shape(conversationRows(conversationTurns(lines), { working: false, unfinished: true, open: new Set(), handed: false, foot: false }))).toEqual(["user:둘", "progress:고칠게요", "run:c2", "text:돌립니다", "user:하나 더"]);
  });
});

describe("the line over the new words (the phone)", () => {
  const talk = [say("user_message_chunk", "고쳐 줘"), say("agent_message_chunk", "볼게요"), run("c1", "ls"), say("agent_message_chunk", "고쳤어요")];
  const marked = (id: string | null, fold: boolean, working = false) => {
    const turns = conversationTurns(threadLines(talk, {}, undefined, talk.map((_, at) => String(at))));
    return shape(withNewWords(conversationRows(turns, { working, open: new Set(), handed: false, foot: false, fold }), turns, id));
  };
  it("stands over the words' own row, and over the one line a finished turn folds them into", () => {
    expect(marked("u3", true)).toEqual(["user:고쳐 줘", "trail", "new_words", "text:고쳤어요"]);
    expect(marked("u1", true)).toEqual(["user:고쳐 줘", "new_words", "trail", "text:고쳤어요"]);
    expect(marked("u1", true, true)).toEqual(["user:고쳐 줘", "new_words", "progress:볼게요", "run:c1", "text:고쳤어요"]);
  });
  it("stands nowhere without new words", () => {
    expect(marked(null, true)).toEqual(["user:고쳐 줘", "trail", "text:고쳤어요"]);
    expect(marked("u9", true)).toEqual(["user:고쳐 줘", "trail", "text:고쳤어요"]);
  });
});
