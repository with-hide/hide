// A Desk thread connected to the store (PRD session-docs-and-assistant
// B25-B29): the real `ThreadPanel` over the sections the core sends, in the
// wire's own shape: a session thread whose page holds ACP updates, the
// `hide` calls the reader named by tool call id, and where the sessions it
// names run, beside the agent rows, the plan and the mission those resolve
// to. Nothing leaves the page: the panel's open, close and input go nowhere.
import { useEffect, useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { outputTrayViews } from "../components/desk/output-shelf";
import { ThreadPanel } from "../components/desk/thread-panel";
import { FindBar } from "../Overlays";
import { useUiStore } from "../ui";
import { SessionHead } from "../components/desk/desk-session";
import { sampleShot } from "../components/sample-shot";
import { keepSent } from "../deskComposer";
import { TooltipProvider } from "../components/ui/tooltip";
import type { DeskJob } from "../desk";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import type { AgentRow, AgentSleep, SessionThreadSection, SnapshotRest, ThreadPage } from "../snapshot";
import { useShellStore } from "../store";
import { OUTPUTS, storyJobs } from "./deskSceneData";
import { missionFixture } from "./MissionScene";
import { planFixture } from "./PlanScene";

export const DESK_THREAD_SCENES = [
  { state: "live", label: "Thread from the store: Hide's parts, a letter each way, a running command (B25, B26, D-75)" },
  { state: "rows", label: "Thread from the store: the agent's words always, the tools between them as gray lines with a failure, a letter each way by kind, a reply, and a question with its answer (mockup v3 sections 2, 4, 5)" },
  { state: "rows-failed-open", label: "Thread from the store: the run with two failed commands opened, one saying under it the first line it printed and the folder it ran in, the other whose record says neither reading 실패 alone (issue 3915)" },
  { state: "asking", label: "Thread from the store: code blocks, and the questions Hide found as a tray behind the box's top (Doop B4, N)" },
  { state: "asking-one", label: "Thread from the store: one question Hide found, a tray behind the box's top in Hide AI's one sentence, the agent's own on a rest, read without Markdown marks" },
  { state: "failed", label: "Thread from the store: a record it cannot read (B27)" },
  { state: "held", label: "Thread from the store: its pane runs another session (B29)" },
  { state: "queued", label: "Thread from the store: words sent while the agent works wait over the box, ■ in send's place (PRD desk-queue B1, B10)" },
  { state: "paused", label: "Thread from the store: the waiting line paused, a line Hide could not confirm (PRD desk-queue B14, B23)" },
  { state: "leftover", label: "Thread from the store: right after ■, the words Claude Code gave back to its terminal input in the strip over the box (operator decision 2026-12-01, words-back option D)" },
  { state: "leftover-refused", label: "Thread from the store: a send held back for words left in the terminal input, the box keeping its own (operator decision 2026-12-01, words-back option D)" },
  { state: "leftover-pane", label: "A pane's conversation mode: the same strip over its box after a send held back for words left in the terminal input (words-back option D)" },
  { state: "sleeping", label: "Thread from the store: asleep, dimmed with the sleep card in its middle and no box (operator decision 2026-11-28, A-1)" },
  { state: "waking", label: "Thread from the store: waking, how old the resumed conversation is" },
  { state: "wake-failed", label: "Thread from the store: a wake that failed, the core's reason, Retry and Start new session" },
  { state: "pictures", label: "Thread from the store: a message with a picture it sent and one its record holds, each a press (operator decision 2026-11-30)" },
  { state: "picture-open", label: "Thread from the store: a message's first picture opened large over the blurred scrim, ‹ › and 1 / 2 (operator decision 2026-11-30)" },
  { state: "background", label: "Thread from the store: where background work ended, each its own gray line above the words after it, a failed command in red with its exit code, a subagent with its length and tool calls, a monitor, a stopped command (operator decision 2026-12-01, option A)" },
  { state: "background-open", label: "Thread from the store: a background command's line and a subagent's line opened, its command and exit code, what it handed back (operator decision 2026-12-01, option A)" },
  { state: "compaction", label: "Thread from the store: where the agent compacted its conversation, one gray divider between its messages, the ones before it kept (operator 2026-12-04)" },
  { state: "turn-end", label: "Thread from the store: turns cut short, each one gray divider with its caption first, the operator's stop with how long it worked and its steps to unfold, a usage limit and an error in the warning colour (operator 2026-12-06)" },
  { state: "running", label: "Thread from the store: the subagents and the background command the session still runs, one line in the tray behind the box's top, how long the oldest has run (Doop page 입력칸 위 · 도는 서브에이전트·백그라운드, candidate A ②)" },
  { state: "running-open", label: "Thread from the store: the running line unfolded, one row each oldest first, a subagent's kind and task, a background command, each its time (candidate A ③)" },
  { state: "running-asking", label: "Thread from the store: a question Hide found and the running line in one tray, the question first, under a hairline (candidate A ⑥)" },
  { state: "running-views", label: "Thread from the store: the tray's three lines in urgency order, 확인할 것, 볼 것 and 도는 중, each one head row folded (Doop page 볼 것 더 잘 보이게 (12-07), candidate B ⑥)" },
  { state: "running-views-open", label: "Thread from the store: the 볼 것 line unfolded under the same head row, the 뷰 N chip's rows of the Views not looked at yet (candidate B ⑤)" },
  { state: "tray-one", label: "Thread from the store: one question, one View and one running session, each its own row a press acts on at once, no count and no chevron (mission-135 one-regular.html ①)" },
  { state: "tray-mixed", label: "Thread from the store: one question, three Views not looked at folded under 볼 것 3 with its count and chevron, one running session (one-regular.html ②)" },
  { state: "tray-mixed-open", label: "Thread from the store: the three Views unfolded, their rows from the head's words, no hairline under the head (one-regular.html ③)" },
  { state: "tray-asks-two", label: "Thread from the store: two questions folded under 확인할 것 2 and one View as its own row (one-regular.html ④)" },
  { state: "find", label: "Thread from the store: ⌘F over the whole record, the hit's message lit in the middle, its pages off the record's end with 최신으로 (operator decision 2026-12-01)" },
] as const;

/** The find scene's term, and the agent's words it lands on. */
const FIND_TERM = "확인";
const FIND_IN = "직접 확인";

/** The stage the pictures scenes' sent file was staged under, and the name the operator's file had. */
const PICTURE_STAGE = "3f2a1b0c-9d8e-4f7a-8b6c-5d4e3f2a1b0c-0";
const PICTURE_NAME = "결제 화면.png";
/** The pictures scenes' message as the composer typed it: the sent file's quoted path before the words. */
const PICTURE_WORDS = `"/Users/me/.hide/state/attachments/${PICTURE_STAGE}-${PICTURE_NAME}" 이 화면 왜 깨져? 헤더가 잘려 보여`;

/** The token-drawn sample screen (`sampleShot`) as its SVG text, for a sent file's bytes and a recorded image's base64. */
const sampleSvg = () => decodeURIComponent(sampleShot().slice(sampleShot().indexOf(",") + 1));

/** The picture the composer sent, kept once as this window keeps a sent thumbnail. */
let sentKept = false;
function keepSentPicture() {
  if (sentKept) return;
  sentKept = true;
  keepSent(PICTURE_STAGE, PICTURE_NAME, new Blob([sampleSvg()], { type: "image/svg+xml" }));
}

/** The message of the pictures scenes: a file the composer sent, the words, and an image the record holds. */
function picturesPage(): ThreadPage {
  return {
    record: "r1", start: 0, updates: [
      asked(PICTURE_WORDS),
      { sessionUpdate: "user_message_chunk", content: { type: "image", mimeType: "image/svg+xml", data: btoa(sampleSvg()) } },
      said("헤더 폭 계산이 좁은 화면에서 제목 칩까지 빼 버려서 그래요. 고칠게요."),
    ],
    parts: {}, sessions: {},
  };
}

/** What the agent row says of its sleep in each sleeping scene. */
const SLEEPS: Partial<Record<SceneState, AgentSleep>> = {
  sleeping: { state: "sleeping", since_unix_ms: Date.now() - 5 * 60 * 60_000, progress: "e2e 기다리는 방식 바꾸는 중", reason: null },
  waking: { state: "waking", since_unix_ms: Date.now() - 5 * 60 * 60_000, reason: null, progress: null },
  "wake-failed": { state: "failed", since_unix_ms: Date.now() - 5 * 60 * 60_000, reason: "agent_wake.not_resumed", progress: null },
};

type SceneState = (typeof DESK_THREAD_SCENES)[number]["state"];

const noop = () => undefined;

/** A question the agent wrote in Markdown: its line reads without the marks and still lights this sentence in its message. */
const MARKED_ASK = "**시간 선택지:** `1일`로 할지 [문서](https://example.com/doc)를 볼지 정해 주세요. 정하기 전에 어느 쪽이 맞는지 한 번 더 확인해 주세요.";

/** The questions Hide found in the asking scene's conversation, oldest first, as `open_asks` lists them: each in Hide AI's one sentence, the agent's own on a rest. */
const ASKS = [
  { id: "ask-1", text: "라이트 캡처 6장이 준비됐어요. 6장 모두 비교할까요?", at_unix_ms: Date.now() - 9 * 60_000, quote: "라이트 캡처 6장을 모두 비교할까요?" },
  { id: "ask-2", text: "라이트만 찍어서 어두운 화면은 확인 못 했어요. 다크 모드도 찍을까요?", at_unix_ms: Date.now() - 2 * 60_000, quote: "다크 모드도 찍을까요?" },
  { id: "ask-3", text: "만료 시간이 정해지지 않았어요. 1일로 할지 문서를 보고 정할지 골라 주세요", at_unix_ms: Date.now() - 60_000, quote: MARKED_ASK },
];

/** The answer the questions were asked in: code in a line, a one-line block and a block of several lines, one too long for the column (Doop N 1 가). */
const ASKED_IN = "라이트 캡처를 찍었어요. 세션은 `hide agent ps`로 볼 수 있어요.\n\n```\nopen https://play.google.com/console\n```\n\n```bash\npnpm --dir web install\npnpm --dir web build\nhide agent list --json | jq -r '.value.items[] | select(.runtime == \"running\") | .name + \" \" + .project'\n```\n\n다크 모드도 찍을까요?\n\n- " + MARKED_ASK;

const row = (pane_id: string, identity_label: string, mark: AgentRow["mark"], agent_kind: string) => ({ pane_id, identity_label, mark, agent_kind, state: { working: mark === "going", asking: mark === "turn" } }) as AgentRow;
const said = (text: string) => ({ sessionUpdate: "agent_message_chunk", content: { type: "text", text } });
const asked = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text } });
const shell = (toolCallId: string, command: string, status: "completed" | "in_progress", extra: Record<string, unknown> = {}) => ({ sessionUpdate: "tool_call", toolCallId, kind: "execute", title: command, status, rawInput: { command }, ...extra });
const edit = (toolCallId: string, path: string, oldText: string, newText: string, status: "completed" | "in_progress") => ({ sessionUpdate: "tool_call", toolCallId, kind: "edit", title: `Edit ${path}`, status, content: [{ type: "diff", path, oldText, newText }] });

/**
 * The Conductor's live page: a finished turn that looked at its mission four
 * times among Hide's other parts (one chip), a letter each way, and a turn
 * still at work whose newest call is an edit.
 */
function conductorPage(now: number, mission: string): ThreadPage {
  return {
    record: "r1", start: 0, updates: [
      asked("Desk 1차를 미션으로 돌려줘"),
      said("계획을 올리고 @1a-desk-room에 첫 층을 맡길게요."),
      shell("p1", "hide task set --file plan.json", "completed"),
      shell("s1", "hide agent spawn --parent here --name 1b-thread", "completed"),
      shell("l1", "hide letter send agent-1a --intent desk:review --body '리뷰 지적 2개 반영해서 다시 올려줘'", "completed"),
      shell("v1", "hide file open shots/thread-dark.png", "completed"),
      shell("m1", `hide mission show --mission ${mission}`, "completed"),
      shell("m2", `hide mission node add --mission ${mission} --key lane`, "completed"),
      shell("p2", "hide task node ui --status done", "completed"),
      shell("m3", `hide mission show --mission ${mission}`, "completed"),
      shell("m4", `hide mission record --mission ${mission} ui c1 --pass`, "completed"),
      said("1b에 스레드를 맡겼고 미션에 lane 노드를 더했어요."),
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "반영했어요. CI 기다리는 중\n실패하면 다시 알릴게요." }, _meta: { hide: { origin: "letter", from: "1a-desk-room" } } },
      said("CI가 끝나면 lane 노드를 띄울게요. 먼저 칩을 고쳐요."),
      shell("r0", "rg -n \"mission\" web/src/threadView.ts", "completed"),
      { sessionUpdate: "tool_call", toolCallId: "rd", kind: "read", title: "Read web/src/components/desk/thread-view.tsx", status: "completed" },
      shell("m5", `hide mission show --mission ${mission}`, "completed"),
      edit("e1", "web/src/desk.ts", "  const work = open.body.slice(0, lastWork + 1);", "  const written = open.body.slice(0, lastWork + 1);\n  const work = onePerTarget(written);", "completed"),
      shell("r1", "node scripts/capture-gallery.mjs --theme dark\n  --scene desk-thread", "completed", { _meta: { hide: { at_ms: now - 12_000 } } }),
      edit("e2", "web/src/components/desk/thread-view.tsx", "a\nb\nc", "a2\nb2\nc2", "in_progress"),
    ],
    parts: {
      p1: { kind: "plan" },
      s1: { kind: "spawn", name: "1b-thread", intent: null, agent_id: "agent-1b" },
      l1: { kind: "letter", to: "agent-1a", body: "리뷰 지적 2개 반영해서 다시 올려줘", letter_kind: null, reply_to: null },
      v1: { kind: "view", view: "file", target: "shots/thread-dark.png", view_id: null },
      m1: { kind: "mission", mission },
      m2: { kind: "mission", mission },
      p2: { kind: "plan" },
      m3: { kind: "mission", mission },
      m4: { kind: "mission", mission },
      m5: { kind: "mission", mission },
    },
    sessions: {
      "agent-1a": { pane_id: "w1:1a", machine: "mac" },
      "agent-1b": { pane_id: "w1:1b", machine: "mac" },
      "1a-desk-room": { pane_id: "w1:1a", machine: "mac" },
    },
  };
}

/**
 * A finished session read from its record: words between runs of tools, one run with a failed command and an edit,
 * a request sent and its reply received as bands, the session's own reply to a letter it was sent, and the agent's
 * question with the operator's answer under it, then Hide's line for a delegated session that ended without a word. A
 * delivered letter is its body alone, as the reader sends it with the envelope's header taken off; the reply's
 * addressee is the one its answer named, or the letter it sent while the ledger keeps it, as the core hands it in `to`;
 * one it cannot name reads as someone.
 */
function rowsPage(): ThreadPage {
  const letter = (text: string, from: string, kind: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text }, _meta: { hide: { origin: "letter", from, kind } } });
  return {
    record: "r1", start: 0, updates: [
      asked("파리크라상 교육 자료를 어떻게 구성할지 계획을 세워 줘."),
      said("근거는 다 모았어요. 계획 문서를 쓸게요."),
      { sessionUpdate: "tool_call", toolCallId: "rd", kind: "read", title: "Read presentation/AGENTS.md", status: "completed" },
      shell("g1", "grep -E \"^#{1,3} \" 09-05-modakbul-intermediate/slides.md", "completed"),
      // A failed command whose record says what it printed and where it ran (issue 3915), and one whose record says neither.
      { ...shell("b1", "git branch --show-current", "completed", { _meta: { hide: { cwd: "~/hide-bot/rooms/1" } } }), status: "failed", content: [{ type: "content", content: { type: "text", text: "fatal: not a git repository (or any of the parent directories): .git\n" } }] },
      { ...shell("a1", "aside repl --account u2 \"await page.goto(...)\"", "completed"), status: "failed" },
      edit("e1", "parikrasang-plan.md", "", "# 파리크라상 교육 계획\n\n1. 입문반", "completed"),
      said("구성안 초안을 썼어요. 리뷰를 맡길게요."),
      shell("l1", "hide letter send agent-1a --kind request --intent plan:review --body '실행 부분 맨 앞에서도 전용 계정 확인을 해 주세요.'", "completed"),
      letter("1) 이후로 지우기 코드가 든 테스트는 HOME=$(mktemp -d)로만 돌렸어요.\n2) 실행 부분 맨 앞에도 같은 확인을 넣었어요.", "1a-desk-room", "reply"),
      said("작업자의 기록을 받았고, 제가 코드를 직접 확인했어요."),
      shell("r1", "hide letter reply letter-41 --intent plan:thanks --body '확인했어요. 고마워요.'", "completed"),
      shell("r2", "hide letter reply letter-12 --intent plan:old --body '지난주 건도 반영했어요.' | head -c 20", "completed"),
      { sessionUpdate: "tool_call", toolCallId: "q1", kind: "other", title: "AskUserQuestion", status: "completed", _meta: { hide: { question: [{ text: "계획 문서를 어디에 둘까요?", choices: ["presentation/", "프로젝트 맨 위"] }] } } },
      { sessionUpdate: "tool_call_update", toolCallId: "q1", status: "completed", _meta: { hide: { answers: ["presentation/"] } } },
      said("presentation/ 에 두었어요."),
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "🦉 Hide 진행: ■ 1a-desk-room (error) · hide inbox" }, _meta: { hide: { origin: "letter", from: "Hide", kind: "progress", summary: "■ 1a-desk-room (error)", notice: { name: "1a-desk-room", stopped: true, reason: "error" } } } },
      said("1a-desk-room이 오류로 멈췄어요. 화면을 볼게요."),
      // A turn cut short is a grey step (operator 2026-12-05); only a program that ended is the red square.
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "🦉 Hide 진행: ■ 1a-desk-room (interrupted) · hide inbox" }, _meta: { hide: { origin: "letter", from: "Hide", kind: "progress", summary: "■ 1a-desk-room (interrupted)", notice: { name: "1a-desk-room", stopped: true, reason: "interrupted" } } } },
      said("1a-desk-room을 다시 볼게요."),
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "🦉 Hide 진행: ■ 1a-desk-room (exited) · hide inbox" }, _meta: { hide: { origin: "letter", from: "Hide", kind: "progress", summary: "■ 1a-desk-room (exited)", notice: { name: "1a-desk-room", stopped: true, reason: "exited" } } } },
    ],
    parts: {
      l1: { kind: "letter", to: "agent-1a", body: "실행 부분 맨 앞에서도 전용 계정 확인을 해 주세요.", letter_kind: "request", reply_to: null },
      r1: { kind: "letter", to: "agent-1a", body: "확인했어요. 고마워요.", letter_kind: "reply", reply_to: "letter-41" },
      // A reply whose answer was cut and whose letter the ledger no longer keeps: Hide cannot name its addressee.
      r2: { kind: "letter", to: null, body: "지난주 건도 반영했어요.", letter_kind: "reply", reply_to: "letter-12" },
    },
    sessions: { "agent-1a": { pane_id: "w1:1a", machine: "mac" }, "1a-desk-room": { pane_id: "w1:1a", machine: "mac" } },
  };
}

/**
 * A session whose background work ended while it worked and rested: a build it moved to the background that failed, a
 * review subagent it did not wait on, one that answered in under a second with no tool call, a monitor whose stream ended
 * and a command it stopped, each drawn where the record
 * says it ended, right above the agent's next words.
 */
function backgroundPage(now: number): ThreadPage {
  const ended = (id: string, at: number, end: Record<string, unknown>, extra: Record<string, unknown> = {}) => ({
    sessionUpdate: "tool_call", toolCallId: `bg:${id}`, kind: end.kind === "subagent" ? "think" : "execute", title: "", status: end.result === "failed" ? "failed" : "completed", ...extra, _meta: { hide: { at_ms: at, background_end: end } },
  });
  return {
    record: "r1", start: 0, updates: [
      asked("후보 빌드 돌려 두고, 리뷰는 서브에이전트한테 맡겨 줘."),
      said("빌드를 뒤에서 돌리고 리뷰를 맡겼어요. 기다리는 동안 문서를 고칠게요."),
      shell("b1", "pnpm --dir desktop package", "completed", { _meta: { hide: { at_ms: now - 25 * 60_000 } } }),
      { sessionUpdate: "tool_call", toolCallId: "t1", kind: "think", title: "Review the background end line", status: "completed" },
      edit("e1", "docs/ui-behavior/session-thread.md", "", "Where background work the agent started ended", "completed"),
      ended("b1x", now - 22 * 60_000 - 59_000, { kind: "command", result: "failed", exit_code: 1, description: "Build the candidate", call: "b1" }),
      said("빌드가 종료 코드 1로 실패했어요. 로그를 보고 고칠게요."),
      shell("r1", "tail -40 package.log", "completed"),
      ended("a1", now - 14 * 60_000, { kind: "subagent", result: "ended", description: "Review the background end line", duration_ms: 616_000, tool_uses: 53, call: "t1" }, {
        content: [{ type: "content", content: { type: "text", text: "리뷰 끝났어요. 막을 것은 없고, 휴대폰 줄에 종료 코드가 빠진 것은 결정대로예요. 작은 것 두 개:\n1. 멈춤 줄의 색이 실패와 같아 보이지 않는지 다크에서 한 번 더 봐 주세요.\n2. 시간이 없는 줄은 끝에 점이 남지 않아야 해요." } }],
      }),
      said("리뷰 지적 두 개를 반영할게요."),
      ended("a2", now - 9 * 60_000, { kind: "subagent", result: "ended", description: "Check arithmetic", duration_ms: 412, tool_uses: 0 }, {
        content: [{ type: "content", content: { type: "text", text: "17 times 3 is 51." } }],
      }),
      ended("m1", now - 6 * 60_000, { kind: "monitor", result: "ended", description: "CI checks on the pull request" }),
      said("CI 감시가 끝났어요. 모두 통과했어요."),
      ended("b2", now - 2 * 60_000, { kind: "command", result: "stopped", description: "Watch the dev server" }),
      said("개발 서버 감시는 멈췄어요. 이제 PR을 열게요."),
    ],
    parts: {},
    sessions: {},
  };
}

/**
 * A session that handed two tasks to subagents and moved its test watch to the background, then rested while they run:
 * the Task calls and the shell call whose start the record holds (`background_start`), drawn as the turn's gray lines.
 */
function runningPage(now: number): ThreadPage {
  const task = (id: string, title: string, at: number) => ({ sessionUpdate: "tool_call", toolCallId: id, kind: "think", title, status: "in_progress", _meta: { hide: { at_ms: at } } });
  return {
    record: "r1", start: 0, updates: [
      asked("로그인 흐름 찾고 깨진 결제 테스트도 고쳐 줘. 테스트는 계속 돌려 두고."),
      { ...said("로그인 흐름 찾기와 깨진 테스트 고치기는 서브에이전트 둘에게 맡겼고, 테스트 감시는 뒤에서 돌려 둘게요. 끝나면 이어서 볼게요."), _meta: { hide: { at_ms: now - 5 * 60_000 - 5_000 } } },
      shell("w1", "pnpm test --watch", "completed", { _meta: { hide: { at_ms: now - 5 * 60_000 } } }),
      { sessionUpdate: "tool_call_update", toolCallId: "bg:w1", _meta: { hide: { background_start: { kind: "command", call: "w1" } } } },
      task("s1", "로그인 흐름이 어디서 토큰을 만드는지 찾기", now - 2 * 60_000),
      task("s2", "깨진 결제 테스트 3개 고치기", now - 40_000),
    ],
    parts: {},
    sessions: {},
  };
}

/**
 * The sessions `runningPage`'s session started, which still work: the tray's session rows, the first with what it does
 * now (the row's `detail`, the words its Desk card reads as `now`) and the second with none yet.
 */
function runningChildren(parent: string, now: number): AgentRow[] {
  const child = (pane: string, title: string, minutes: number, detail: string | null): AgentRow => {
    const base = row(pane, title, "going", "codex");
    return {
      ...base,
      lineage_parent_pane_id: parent,
      detail,
      state: { ...base.state, line: detail ? { text: detail, mode: "quiet" } : null, mark_tone: { kind: "working", read: false }, chip_tone: { kind: "working", read: false } },
      last_prompt_at_unix_ms: now - minutes * 60_000,
      turn: { phase: "working", started_at_unix_ms: now - minutes * 60_000, left: { background: 0, children: 0, subagents: 0 } },
    } as AgentRow;
  };
  return [child("w1:7c", "결제 테스트 정리", 6, "thread-asks.tsx 머리 줄 합치는 중"), child("w1:7d", "로그인 화면 문구 다듬기", 1, null)];
}

/** The row of the session `runningPage` draws: the sessions it started, the subagents its hooks count and name, and the command its turn left running. */
function runningRow(base: AgentRow, now: number): AgentRow {
  return {
    ...base,
    lineage_child_pane_ids: ["w1:7c", "w1:7d"],
    direct_child_counts: { error: 0, approval: 0, question: 0, working: 2, done: 0 },
    mark: "waiting",
    state: { ...base.state, working: false, asking: false },
    wait: "subagents",
    subagents: 2,
    subagent_rows: [
      { id: "a1", kind: "Explore", task: "로그인 흐름이 어디서 토큰을 만드는지 찾기", started_unix_ms: now - 2 * 60_000 },
      { id: "a2", kind: "general-purpose", task: "깨진 결제 테스트 3개 고치기", started_unix_ms: now - 40_000 },
    ],
    turn: { phase: "waiting", waits_on: "subagents", left: { background: 1, children: 0, subagents: 2 } },
  };
}

/** The row of a session that started one session, which still works, and runs nothing else: the tray's one running row. */
function runningOneRow(base: AgentRow): AgentRow {
  return {
    ...base,
    lineage_child_pane_ids: ["w1:7c"],
    direct_child_counts: { error: 0, approval: 0, question: 0, working: 1, done: 0 },
    mark: "waiting",
    state: { ...base.state, working: false, asking: false },
    turn: { phase: "waiting", left: { background: 0, children: 1, subagents: 0 } },
  };
}

/** A session that compacted its conversation while it worked: the messages before it stay, one divider says where. */
function compactionPage(now: number): ThreadPage {
  return {
    record: "r1", start: 0, updates: [
      asked("로그인 화면 다크 모드 깨지는 거 고쳐 줘."),
      said("헤더 색이 토큰을 안 쓰고 있었어요. 고치고 테스트를 돌릴게요."),
      shell("c1", "pnpm --dir web test login", "completed"),
      { sessionUpdate: "tool_call_update", toolCallId: `compaction:${now - 3 * 60_000}`, _meta: { hide: { at_ms: now - 3 * 60_000, compaction: true } } },
      said("테스트가 통과했어요. 라이트 모드도 같이 확인했어요."),
    ],
    parts: {},
    sessions: {},
  };
}

/** Three turns cut short: the operator's stop after a command, a usage limit, an error with no steps. */
function turnEndPage(now: number): ThreadPage {
  const at = (ms: number) => ({ _meta: { hide: { at_ms: ms } } });
  const end = (id: string, reason: string, ms: number) => ({ sessionUpdate: "tool_call_update", toolCallId: `turn_end:${id}`, _meta: { hide: { at_ms: ms, turn_end: { reason } } } });
  const first = now - 30 * 60_000;
  return {
    record: "r1", start: 0, updates: [
      { ...asked("로그인 화면 다크 모드 깨지는 거 고쳐 줘."), ...at(first) },
      said("헤더 색부터 볼게요."),
      shell("c1", "rg -n 'bg-white' web/src/login", "completed", at(first + 2_000)),
      end("u1", "interrupted", first + 4_000),
      { ...asked("PR 목록 정리해 줘."), ...at(first + 60_000) },
      shell("c2", "gh pr list --state open", "completed", at(first + 70_000)),
      said("열린 PR 12개를 읽고 있어요."),
      end("u2", "limit", first + 60_000 + 4 * 60_000 + 12_000),
      { ...asked("다시 해 줘."), ...at(now - 2 * 60_000) },
      end("u3", "error", now - 2 * 60_000 + 3_000),
    ],
    parts: {},
    sessions: {},
  };
}

function thread(pane: string, page: ThreadPage | null, extra: Partial<SessionThreadSection> = {}): SessionThreadSection {
  return { generation: 1, state: "ready", pane_id: pane, machine: "mac", failure: null, pane: "same", connected: true, has_older: false, older: "idle", tail: page, input: null, queue: null, choice: {}, newer: "loading", leftover: null, ...extra };
}

export function DeskThreadScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = (params.get("state") ?? "live") as SceneState;
  if (!DESK_THREAD_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown Desk thread scene ${state}`);
  if (state === "pictures" || state === "picture-open") keepSentPicture();
  const now = useMemo(() => Date.now(), []);
  const jobs = useMemo(() => storyJobs(now), [now]);
  const actions = useMemo(() => createActions(() => true), []);
  const missions = useMemo(() => missionFixture("running", now), [now]);
  const plan = useMemo(() => planFixture("running", now), [now]);
  // The job counts the plan the store holds for its pane, so the head's plan chip and the plan part agree.
  const job: DeskJob = useMemo(() => {
    const base = state.startsWith("asking") ? jobs.gallery! : jobs.conductor!;
    // A sleeping session's card reads asleep: no turn of it is running.
    return { ...base, ...(state in SLEEPS ? { activity: "sleeping" as const, mark: "asleep" as const } : {}), plan: { done: plan.progress.done, total: plan.progress.total } };
  }, [jobs, plan, state]);

  useLayoutEffect(() => {
    const sleep = SLEEPS[state] ?? null;
    const own = sleep ? { ...row(job.pane_id!, job.title, "asleep", job.agent_kind), state: { working: false, asking: false }, sleep } as AgentRow : row(job.pane_id!, job.title, state === "paused" || state.startsWith("rows") || state.startsWith("leftover") ? "done" : (job.mark ?? "going"), job.agent_kind);
    const rows = [row("w1:1a", "1a 방 화면", "done", "codex"), row("w1:1b", "1b 스레드 화면", "going", "codex"), ...(state.startsWith("running") ? [runningRow(own, now), ...runningChildren(own.pane_id, now)] : state === "tray-one" || state.startsWith("tray-mixed") ? [runningOneRow(own), runningChildren(own.pane_id, now)[0]!] : [own])];
    const page: Record<SceneState, SessionThreadSection> = {
      live: thread(job.pane_id!, conductorPage(now, missions.mission.id)),
      rows: thread(job.pane_id!, rowsPage()),
      "rows-failed-open": thread(job.pane_id!, rowsPage()),
      "asking-one": thread(job.pane_id!, { record: "r1", start: 0, updates: [asked("gallery 캡처를 라이트·다크로 찍어서 나란히 비교해줘"), { ...said(`라이트 캡처를 찍었어요.\n\n- ${MARKED_ASK}`), _meta: { hide: { at_ms: Date.now() - 10 * 60_000 } } }], parts: {}, sessions: {} }),
      asking: thread(job.pane_id!, { record: "r1", start: 0, updates: [asked("gallery 캡처를 라이트·다크로 찍어서 나란히 비교해줘"), shell("c1", "node scripts/capture-gallery.mjs --theme light", "completed"), { ...said(ASKED_IN), _meta: { hide: { at_ms: Date.now() - 10 * 60_000 } } }], parts: {}, sessions: {} }),
      failed: thread(job.pane_id!, null, { state: "failed", failure: "no_record" }),
      held: thread(job.pane_id!, conductorPage(now, missions.mission.id), { pane: "changed" }),
      queued: thread(job.pane_id!, conductorPage(now, missions.mission.id), { queue: { state: "waiting", max: 8, full: false, lines: [
        { id: 1, text: "테스트도 같이 돌려 줘", files: [], sending: false },
        { id: 2, text: "끝나면 PR 열어 주고, 본문에 라이트와 다크 캡처를 나란히 넣어 줘. 캡처는 갤러리에서 찍은 걸로 쓰고 크기는 패널만 잘라 줘.", files: ["thread-dark.png"], sending: false },
      ] } }),
      paused: thread(job.pane_id!, conductorPage(now, missions.mission.id), { queue: { state: "paused", max: 8, full: false, lines: [
        { id: 1, text: "테스트도 같이 돌려 줘", files: [], sending: false, failure: "uncertain" },
        { id: 2, text: "끝나면 PR 열어 줘", files: [], sending: false },
      ] } }),
      leftover: thread(job.pane_id!, rowsPage(), { leftover: { text: "로그인 버그 고쳐줘", refused: false } }),
      "leftover-refused": thread(job.pane_id!, rowsPage(), { leftover: { text: "로그인 버그 고쳐줘", refused: true } }),
      "leftover-pane": thread(job.pane_id!, rowsPage(), { leftover: { text: "로그인 버그 고쳐줘", refused: true } }),
      sleeping: thread(job.pane_id!, conductorPage(now, missions.mission.id)),
      waking: thread(job.pane_id!, conductorPage(now, missions.mission.id)),
      "wake-failed": thread(job.pane_id!, conductorPage(now, missions.mission.id)),
      pictures: thread(job.pane_id!, picturesPage()),
      "picture-open": thread(job.pane_id!, picturesPage()),
      find: thread(job.pane_id!, null, { has_older: true, detached: true, newer: "idle" }),
      background: thread(job.pane_id!, backgroundPage(now)),
      "background-open": thread(job.pane_id!, backgroundPage(now)),
      compaction: thread(job.pane_id!, compactionPage(now)),
      "turn-end": thread(job.pane_id!, turnEndPage(now)),
      running: thread(job.pane_id!, runningPage(now)),
      "running-open": thread(job.pane_id!, runningPage(now)),
      "running-asking": thread(job.pane_id!, runningPage(now)),
      "running-views": thread(job.pane_id!, runningPage(now)),
      "running-views-open": thread(job.pane_id!, runningPage(now)),
      "tray-one": thread(job.pane_id!, runningPage(now)),
      "tray-mixed": thread(job.pane_id!, runningPage(now)),
      "tray-mixed-open": thread(job.pane_id!, runningPage(now)),
      "tray-asks-two": thread(job.pane_id!, runningPage(now)),
    };
    // The model Hide launched the Conductor with, which the head's second line names (letter-18465).
    const overview_graph = { sessions: [{ device_id: "mac", pane_id: job.pane_id!, session_digest: "d", launch_model: "opus", launch_effort: "high" }] };
    const rest = { ...missions.rest, plans: { items: [{ ...plan, pane_id: job.pane_id! }] }, overview_graph } as unknown as SnapshotRest;
    // The find scene's page is a kept one a find's jump read, off the record's end, and its hit is the agent's words it names.
    const found = rowsPage();
    const update = found.updates.findIndex((one) => JSON.stringify(one).includes(FIND_IN));
    useShellStore.setState({
      rest, agents: rows, connection: "live", sessionThread: page[state], focusedPaneId: job.pane_id!,
      sessionThreadHistory: { generation: 1, pages: state === "find" ? [found] : [] },
      sessionThreadFind: state === "find" ? { generation: 1, term: FIND_TERM, index: 2, total: 7, truncated: false, searching: false, current: { record: found.record, start: found.start, update } } : null,
    });
    // After the rows, which a conversation shown over a pane is checked against.
    useUiStore.setState(state === "find" ? { overlay: "find", paneConversation: { paneId: job.pane_id!, session: "gallery" } } : { overlay: "none", paneConversation: null });
    // A send refused for the terminal's words keeps the box's own, unsent.
    useUiStore.setState({ sessionDrafts: state === "leftover-refused" || state === "leftover-pane" ? [{ pane: job.pane_id!, device: null, text: "테스트도 같이 돌려줘" }] : [] });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", params.get("scale") ?? "1");
  }, [job, missions, now, plan, state, theme, params]);

  // The open picture is reached as the operator reaches it: a press on the message's first picture, once the conversation draws it.
  useEffect(() => {
    if (state !== "picture-open") return undefined;
    const press = () => {
      const first = document.querySelector<HTMLElement>("[data-desk-attachment-open]");
      if (!first) return false;
      first.click();
      return true;
    };
    if (press()) return undefined;
    const watch = new MutationObserver(() => { if (press()) watch.disconnect(); });
    watch.observe(document.body, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, [state]);

  // The opened lines are reached as the operator reaches them: a press on each, once the conversation draws them.
  useEffect(() => {
    if (state !== "background-open") return undefined;
    const press = () => {
      const lines = [...document.querySelectorAll<HTMLElement>('[data-conversation-background-line="folded"]')];
      if (lines.length < 2) return false;
      lines.forEach((line) => line.click());
      return true;
    };
    if (press()) return undefined;
    const watch = new MutationObserver(() => { if (press()) watch.disconnect(); });
    watch.observe(document.body, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, [state]);

  // The run with the failures is opened as the operator opens it: a press on its gray line, once the conversation draws it.
  useEffect(() => {
    if (state !== "rows-failed-open") return undefined;
    const press = () => {
      const line = [...document.querySelectorAll<HTMLElement>('[data-conversation-run="folded"]')].find((run) => run.querySelector("[data-tool-failed]"));
      if (!line) return false;
      line.click();
      return true;
    };
    if (press()) return undefined;
    const watch = new MutationObserver(() => { if (press()) watch.disconnect(); });
    watch.observe(document.body, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, [state]);

  // The running line is unfolded as the operator unfolds it: a press on it, once the tray draws it.
  useEffect(() => {
    if (state !== "running-open" && state !== "running-views-open" && state !== "tray-mixed-open") return undefined;
    const press = () => {
      const line = document.querySelector<HTMLElement>(state === "running-open" ? '[data-running-tray="folded"]' : '[data-tray-views-head]');
      if (!line) return false;
      line.click();
      return true;
    };
    if (press()) return undefined;
    const watch = new MutationObserver(() => { if (press()) watch.disconnect(); });
    watch.observe(document.body, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, [state]);

  // The find bar holds the term the operator typed, as typing it leaves it.
  useEffect(() => {
    if (state !== "find") return undefined;
    const type = () => {
      const input = document.querySelector<HTMLInputElement>("[data-find-bar] input");
      if (!input) return false;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, FIND_TERM);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    };
    if (type()) return undefined;
    const watch = new MutationObserver(() => { if (type()) watch.disconnect(); });
    watch.observe(document.body, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, [state]);

  return (
    <TooltipProvider>
      <div className="flex h-screen min-w-0 justify-end bg-background text-foreground" data-desk-thread-scene={state}>
        <div className="flex min-h-0 w-full max-w-(--size-lane-ideal) min-w-0 flex-col border-l border-border">
          {state === "find" ? <FindBar actions={actions} paneId={job.pane_id!} /> : null}
          <ThreadPanel job={job} paneId={job.pane_id} actions={actions} paneConversation={state === "leftover-pane"} handedBy={state.startsWith("asking") ? job : null} asks={state === "asking" ? ASKS : state === "tray-asks-two" ? ASKS.slice(1) : state === "asking-one" || state === "running-asking" || state.startsWith("running-views") || state.startsWith("tray-") ? ASKS.slice(2) : undefined} onAsk={noop} views={state.startsWith("running-views") ? outputTrayViews([OUTPUTS.compareLight, OUTPUTS.compareDark, OUTPUTS.notes], noop) : state.startsWith("tray-mixed") ? outputTrayViews([OUTPUTS.compareLight, OUTPUTS.compareDark, OUTPUTS.light3], noop) : state === "tray-one" || state === "tray-asks-two" ? outputTrayViews([OUTPUTS.compareLight], noop) : null} head={<SessionHead paneId={job.pane_id!} title={job.title} job={job} row={null} pane={null} machine={state === "live" ? "Mac mini" : null} disconnected={false} sleeping={state in SLEEPS} explorerOpen={false} filesChord="⇧⌘E" terminalChord="⌘J" deskActions={actions} onFiles={noop} onTerminal={noop} onOwnTab={noop} />} onTerminal={noop} onMission={noop} outputOf={(output) => output} onOutput={noop} onSession={noop} onCopy={() => Promise.resolve(true)} />
        </div>
      </div>
    </TooltipProvider>
  );
}
