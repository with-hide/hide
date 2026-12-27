// Invented Desk values for the gallery's Desk scenes (PRD
// session-docs-and-assistant, Desk 1차): agents, conversations, jobs in every
// state, threads as ACP updates and outputs. Names, counts and paths are
// made up; nothing here is read from a machine.
import type { AcpSessionUpdate, DeskAgent, DeskItem, DeskJob, DeskMention, DeskMission, DeskOption, DeskOutput, DeskSessionRef, DeskTurnLine, SessionFacts, SessionViewKind, ThreadHidePart } from "../desk";
import { recordCard } from "../desk";
import type { DeskRecord, DeskSessionChip, Mission, RowMark } from "../snapshot";
import type { MentionProject, MentionSession } from "../components/desk/desk-mention-menu";
import { planFixture } from "./PlanScene";

const MINUTE = 60_000;

/** A picture of a capture: a filled card, in named colours so no literal reaches the source rules. */
function picture(ground: string, card: string, line: string): string {
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 500 200'><rect width='500' height='200' fill='${ground}'/><rect x='24' y='24' width='300' height='152' rx='10' fill='${card}'/><rect x='44' y='48' width='180' height='14' rx='4' fill='${line}'/><rect x='44' y='76' width='240' height='10' rx='4' fill='${line}' opacity='0.6'/><rect x='44' y='96' width='200' height='10' rx='4' fill='${line}' opacity='0.6'/><rect x='348' y='24' width='128' height='152' rx='10' fill='${card}'/></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

export const PICTURES = {
  light: picture("whitesmoke", "white", "lightsteelblue"),
  dark: picture("black", "darkslategray", "slategray"),
  page: picture("aliceblue", "lightcyan", "cadetblue"),
};

const EFFORTS = [{ id: "low", label: "low" }, { id: "medium", label: "medium" }, { id: "high", label: "high" }];

/** The agents switched on in Settings › Agents, as Desk lists them (D-79, D-81): Grok cannot be held in its ask mode. */
export const AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus 5.5" }, { id: "sonnet", label: "Sonnet 5.5" }], efforts: EFFORTS },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", models: [{ id: "gpt", label: "GPT-6" }, { id: "gpt-mini", label: "GPT-6 mini" }], efforts: EFFORTS },
  { id: "pi", label: "Pi", state: "ready", detail: null, signed_in: true, login_command: "pi /login", models: [], efforts: [] },
  { id: "omp", label: "omp", state: "ready", detail: null, signed_in: null, login_command: "omp login", models: [], efforts: [] },
  { id: "grok", label: "Grok", state: "ready", detail: null, signed_in: true, login_command: "grok login", models: [], efforts: [] },
  { id: "agy", label: "Antigravity", state: "ready", detail: null, signed_in: false, login_command: "agy", models: [], efforts: [] },
];

/**
 * The agents with profiles on this machine (mission-132): Claude's `work` a bot can take, its `personal` signed out,
 * and Codex's `wrapped`, whose own program starts with words (npm's Windows launcher) its bot cannot pass on.
 */
export const AGENTS_PROFILED: DeskAgent[] = AGENTS.map((agent) =>
  agent.id === "claude"
    ? { ...agent, profiles: [{ id: "p-work", name: "work", refused: null }, { id: "p-personal", name: "personal", refused: "signed_out" }] }
    : agent.id === "codex"
      ? { ...agent, profiles: [{ id: "p-wrapped", name: "wrapped", refused: "program" }] }
      : agent,
);

/** A profile picked with a model whose name is long, as Claude Code's session offers it: the bar gives way in a narrow column. */
export const AGENTS_LONG_MODEL: DeskAgent[] = AGENTS_PROFILED.map((agent) =>
  agent.id === "claude" ? { ...agent, models: [{ id: "default", label: "Default (recommended)" }, ...agent.models] } : agent,
);

/** Right after Desk is turned on: every adapter not in place downloads at once (D-80). */
export const AGENTS_PREPARING: DeskAgent[] = AGENTS.map((agent) => (agent.id === "codex" || agent.id === "pi" ? { ...agent, state: "preparing" } : agent));

const output = (id: string, kind: DeskOutput["kind"], label: string, seen: boolean, thumb: string | null = null): DeskOutput => ({ id, kind, label, seen, thumb, pr_state: null, device_id: "local", checkout: "/repo/herdr-ide", path: kind === "page" || kind === "pr" ? null : `/repo/herdr-ide/${label}`, url: kind === "page" ? `http://localhost:5173/${label}` : null });

export const OUTPUTS = {
  light1: output("o-light-1", "image", "light-1.png", true, PICTURES.light),
  light2: output("o-light-2", "image", "light-2.png", true, PICTURES.light),
  light3: output("o-light-3", "image", "light-3.png", false, PICTURES.light),
  compareLight: output("o-compare-light", "image", "compare-light.png", false, PICTURES.light),
  compareDark: output("o-compare-dark", "image", "compare-dark.png", false, PICTURES.dark),
  notes: output("o-notes", "doc", "notes.md", true),
  galleryPage: output("o-gallery-page", "page", "gallery · desk", true, PICTURES.page),
  pr: { ...output("o-pr-41", "pr", "PR #41 자막 수정", true), pr_state: "merged" },
};

export const MISSION: DeskMission = { id: "mission-desk", title: "Desk 1차", status: "running", done: 2, total: 6, turn: null, delay: null, delay_until_unix_ms: null };

/** Sessions as the chips inside a line name them. */
export const SESSIONS = {
  recordNow: { name: "record-now", mark: "going", agent_kind: "codex" } satisfies DeskSessionRef,
  gallery: { name: "갤러리 캡처 비교", mark: "turn", agent_kind: "claude" } satisfies DeskSessionRef,
  review: { name: "캡처 차이 리뷰", mark: "going", agent_kind: "codex" } satisfies DeskSessionRef,
  room: { name: "1a-desk-room", mark: "done", agent_kind: "codex" } satisfies DeskSessionRef,
};

/** The mark the sidebar row would carry for what its agent does: hided sends it with the job; the gallery invents it the same way. */
function markOf(job: DeskJob): RowMark | null {
  if (job.state === "starting") return "waiting";
  switch (job.activity) {
    case "working":
      return "going";
    case "asking":
      return "turn";
    case "done":
      return job.read ? "quiet" : "done";
    case "sleeping":
      return "asleep";
    case null:
      return null;
  }
}

/** A job as the wire sends it; `mark` follows its state unless given. */
export function deskJob(job: DeskJob, extra: Partial<DeskJob>): DeskJob {
  const next = { ...job, ...extra };
  return { ...next, mark: extra.mark !== undefined ? extra.mark : markOf(next) };
}

/** The panes of the sessions Desk writes to. */
const PANES: Record<string, string> = { "record-now": "w1:record-now", "갤러리 캡처 비교": "w1:gallery" };

const base = (now: number) => (id: string, title: string, extra: Partial<DeskJob>): DeskJob => deskJob({
  id, title, agent_id: `agent-${id}`, pane_id: `w1:${id}`, agent_kind: "claude",
  project: { workspace_id: "herdr-ide", label: "herdr-ide" },
  location: { kind: "checkout", label: "herdr-ide" },
  state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null,
  pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null, mark: null, mark_read: false,
  machine: null, disconnected: false, changed_at_unix_ms: now - 5 * MINUTE, read: false, mission: null, workers: [], outputs_more: false, thread: null, bot: null,
}, extra);

const MENTION_BRANCH = { kind: "worktree", label: "desk/mention-button" } as const;

/** The jobs of the room's story (scenes 1, 2, 2-1 and 4-7). */
export function storyJobs(now: number): Record<string, DeskJob> {
  const job = base(now);
  const jobs: DeskJob[] = [
    job("mention", "mention 버튼 정리", { location: MENTION_BRANCH, now: "테스트 돌리는 중", plan: { done: 6, total: 14 }, pull_requests: [{ number: 1903, state: "pending" }], changed_at_unix_ms: now - 12 * MINUTE }),
    job("gallery", "갤러리 캡처 비교", { activity: "asking", ask: "question", question: "다크 모드도 찍을까요?", outputs: [OUTPUTS.compareLight, OUTPUTS.light1, OUTPUTS.light2], changed_at_unix_ms: now - 9 * MINUTE }),
    job("release", "release 노트 초안", { activity: "done", summary: "초안을 notes.md에 썼어요", outputs: [OUTPUTS.notes], changed_at_unix_ms: now - 62 * MINUTE }),
    job("record", "record-now", { activity: "asking", ask: "approval", question: "rm -rf web/dist", agent_kind: "codex", changed_at_unix_ms: now - 2 * MINUTE }),
    job("conductor", "Desk 1차", { now: "Conductor · ui 다듬기 외 1", mission: MISSION, workers: ["w1:1a", "w1:1b"], changed_at_unix_ms: now - 22 * MINUTE }),
    job("1a", "1a 방 화면", { activity: "done", read: true, location: { kind: "worktree", label: "feat/desk-host" }, summary: "리뷰 기다림", pull_requests: [{ number: 1905, state: "pending" }], agent_kind: "codex" }),
    job("1b", "1b 스레드 화면", { location: { kind: "worktree", label: "feat/desk-thread" }, now: "ThreadView 턴 묶기", changed_at_unix_ms: now - 6 * MINUTE }),
    job("reel", "reel 자막 수정", { project: { workspace_id: "creator", label: "creator" }, location: { kind: "checkout", label: "creator" }, machine: "mini", disconnected: true, now: "자막 타이밍 맞추는 중", agent_kind: "codex", changed_at_unix_ms: now - 31 * MINUTE }),
  ];
  return Object.fromEntries(jobs.map((one) => [one.id, one]));
}

/** The card scene: every state a card draws, each with the one chip that matters in it (B16-B24, B36-B39). */
export function everyStateJobs(now: number): { label: string; job: DeskJob }[] {
  const job = base(now);
  return [
    { label: "작업 중 · 작업 단계 칩", job: job("c-working", "mention 버튼 정리", { location: MENTION_BRANCH, now: "테스트 돌리는 중", plan: { done: 6, total: 14 } }) },
    { label: "물어봄 · 결과물 칩", job: job("c-asking", "갤러리 캡처 비교", { activity: "asking", ask: "question", question: "다크 모드도 찍을까요?", outputs: [OUTPUTS.compareLight, OUTPUTS.light1, OUTPUTS.light2] }) },
    { label: "허락 기다림 (터미널의 권한 질문)", job: job("c-permission", "record-now", { activity: "asking", ask: "approval", question: "rm -rf web/dist", agent_kind: "codex" }) },
    { label: "끝남 · PR", job: job("c-done", "pane header @ hover", { activity: "done", location: { kind: "worktree", label: "desk/pane-mention" }, summary: "PR을 열었고 CI 통과", pull_requests: [{ number: 1910, state: "mergeable" }] }) },
    { label: "미션 (Conductor)", job: job("c-conductor", "Desk 1차", { now: "Conductor · 지금 ui 다듬기 외 1", mission: MISSION }) },
    { label: "미션 판단", job: job("c-decision", "Desk 1차", { activity: "asking", ask: "decision", question: "1b를 공용 부품 머지 전에 시작할까요?", mission: { ...MISSION, turn: "decision" } }) },
    { label: "작업 단계 검토", job: job("c-review", "문서 정리", { activity: "asking", ask: "plan_review", question: "5단계", plan: { done: 0, total: 5 }, agent_kind: "codex" }) },
    { label: "다른 기기", job: job("c-mini", "reel 자막 수정", { project: { workspace_id: "creator", label: "creator" }, machine: "mini", now: "자막 타이밍 맞추는 중", agent_kind: "codex" }) },
    { label: "다른 기기, 연결 끊김 (흐림)", job: job("c-mini-off", "reel 자막 수정", { project: { workspace_id: "creator", label: "creator" }, machine: "mini", disconnected: true, now: "12분 전까지의 기록", agent_kind: "codex" }) },
    { label: "나도 참여 중", job: job("c-joined", "mention 버튼 정리", { location: MENTION_BRANCH, joined: true, now: "아이콘 14로 줄이는 중" }) },
    { label: "대기", job: job("c-queued", "로그 정리", { state: "queued", activity: null, queue_position: 2 }) },
    { label: "실패", job: job("c-failed", "릴스 썸네일 3안", { state: "failed", activity: null, reason: "spawn_failed", project: { workspace_id: "creator", label: "creator" }, agent_kind: "codex" }) },
    { label: "끝남 (흐림)", job: job("c-ended", "의존성 올리기", { state: "ended", activity: null, location: { kind: "worktree", label: "desk/bump-deps" } }) },
    { label: "취소됨", job: job("c-cancelled", "아이콘 크기 맞추기", { state: "cancelled", activity: null }) },
    { label: "잠듦", job: job("c-asleep", "문서 정리", { activity: "sleeping", agent_kind: "codex" }) },
    { label: "내 탭으로 옮김 · 작업 중", job: job("c-moved-working", "파리크라상 교육 자료 구성안", { state: "moved_out", now: "Drive에서 입문반 파일 찾는 중" }) },
    { label: "내 탭으로 옮김 · 물어봄", job: job("c-moved-asking", "파리크라상 교육 자료 구성안", { state: "moved_out", activity: "asking", ask: "question", question: "구성안을 이대로 확정할까요?" }) },
    { label: "내 탭으로 옮김 · 끝남 (흐림)", job: job("c-moved-done", "아이콘 크기 맞추기", { state: "moved_out", activity: "done", summary: "아이콘을 14로 줄였어요" }) },
    { label: "보관됨 (흐림)", job: job("c-archived", "로그 정리", { state: "archived", activity: null }) },
  ];
}

export const MENTIONS: DeskMention[] = [
  { kind: "session", name: "record-now", id: "agent-record-now", mark: "going", agent_kind: "codex" },
  { kind: "session", name: "1a-desk-room", id: "agent-1a", mark: "done", agent_kind: "codex" },
  { kind: "project", name: "herdr-ide", id: "~/projects/herdr-ide" },
  { kind: "project", name: "creator", id: "~/creator" },
];

const at = (now: number, minutes: number) => now - minutes * MINUTE;


/** A letter Desk sent: handed work (`request`) or another letter, with its first line. */
const letter = (id: number, session: DeskSessionRef, kind: string, line: string, read: boolean): DeskItem => ({ kind: "handed", id, agent_id: `agent-${id}`, pane_id: PANES[session.name]!, name: session.name, project: "herdr-ide", letter_kind: kind, line, letter_id: `letter-${id}`, read, agent_kind: session.agent_kind, mark: session.mark });

/** A session a reply names, as the wire sends its chip. */
const chip = (session: DeskSessionRef): DeskSessionChip => ({ ...session, pane_id: PANES[session.name]! });

/** Scene 2: a hand-off that started three threads, a task handed to a session already on it, and Desk thinking. */
export function handoffItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 1, text: "@project(~/projects/herdr-ide herdr-ide) mention 버튼 정리하고 PR까지, 갤러리 캡처 라이트·다크 비교, release 노트 초안도 맡겨줘", at_ms: at(now, 15), mentions: [MENTIONS[2]!] },
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 2, text: "스레드 세 개를 띄울게요.\n\n띄웠어요. mention 버튼은 PR로 낼 일이라 새 worktree에서 해요.", at_ms: at(now, 15), state: "done", thought_ms: null, steps: {} },
    { kind: "job", id: 3, job_id: "mention" },
    { kind: "job", id: 4, job_id: "gallery" },
    { kind: "job", id: 5, job_id: "release" },
    { kind: "user", id: 6, text: "@session(agent-record-now record-now) 갤러리 숫자 줄인 거 다크에서도 확인해줘", at_ms: at(now, 6), mentions: [MENTIONS[0]!] },
    letter(7, SESSIONS.recordNow, "request", "갤러리 숫자 줄인 거 다크에서도 확인해줘", true),
    { kind: "user", id: 8, text: "mention 버튼 PR 올라갔어?", at_ms: at(now, 0), mentions: [] },
  ];
}

const utf8 = (text: string) => new TextEncoder().encode(text).length;

/** A Desk call as its turn line keeps it: a command, its state, and what came out. */
function deskCall(at: number, id: string, command: string, status: "completed" | "failed" | "in_progress", output: string | null = null, startedAt: number | null = null): DeskTurnLine {
  return { kind: "tool", at, call: { sessionUpdate: "tool_call", toolCallId: id, title: "Bash", kind: "execute", status, rawInput: { command }, ...(output ? { content: [{ type: "content", content: { type: "text", text: output } }] } : {}), _meta: { hide: { at_ms: startedAt ?? 0 } } } };
}

/**
 * Scene 8 (mockup v3 section 8): Desk's turns drawn as a session's are. A turn that thought, ran four commands and
 * started a session; one whose words stand between its calls, one call failed and a letter went to a session; and a
 * turn past its cap, whose gray line says how many earlier lines were left out.
 */
export function turnLineItems(now: number): DeskItem[] {
  const first = "파리크라상 자료 구성 계획을 creator에 시작했어요. Opus 5.5, effort high이고, 끝나면 구성안을 Hide에서 열어 둘게요.";
  const before = "갤러리 세션이 같은 파일을 고치고 있는지 먼저 볼게요.";
  const after = "record-now에 다크 캡처 확인을 맡겼어요. 테스트 하나는 지금 고칠 수 없어 그대로 두었어요.";
  return [
    { kind: "user", id: 81, text: "파리크라상 자료 구성 계획 세션 하나 띄워 줘.", at_ms: at(now, 12), mentions: [] },
    { kind: "job", id: 82, job_id: "gallery" },
    {
      kind: "reply", id: 83, agent: "claude", text: first, at_ms: at(now, 11), state: "done", thought_ms: 100_000, mentions: [], missions: [],
      lines: [
        { kind: "thought", at: 0, text: "creator 프로젝트와 지금 도는 세션을 먼저 확인하고, 같은 일을 하는 세션이 없으면 새로 띄운다." },
        deskCall(0, "c1", "hide agent list --json", "completed", "9 sessions"),
        deskCall(0, "c2", "hide project list", "completed", "creator\nhide\nnotes"),
        deskCall(0, "c3", "ls ~/creator/presentation", "completed", "decks\nREADME.md"),
        deskCall(0, "c4", "hide agent spawn --project creator --intent parikrasang-plan --brief-file plan.md", "completed", "agent-77 started"),
        { kind: "item", at: 0, id: 82 },
      ], steps: {},
    },
    { kind: "user", id: 84, text: "다크 캡처도 확인시켜 줘.", at_ms: at(now, 6), mentions: [] },
    letter(85, SESSIONS.recordNow, "request", "갤러리 숫자 줄인 거 다크에서도 확인해줘", true),
    {
      kind: "reply", id: 86, agent: "claude", text: after, at_ms: at(now, 5), state: "done", thought_ms: 4_000, mentions: [], missions: [],
      lines: [
        { kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: before } } },
        deskCall(0, "c5", "hide agent show record-now", "completed", "working · tests"),
        deskCall(0, "c6", "pnpm --dir web test gallery", "failed", "1 failed: gallery numbers dark"),
        { kind: "item", at: 0, id: 85 },
      ], steps: {},
    },
    { kind: "user", id: 87, text: "오늘 끝난 세션들 정리해 줘.", at_ms: at(now, 3), mentions: [] },
    {
      kind: "reply", id: 88, agent: "codex", text: "오늘 끝난 세션은 열두 개예요. 결과물은 Desk의 데스크에 모았어요.", at_ms: at(now, 2), state: "done", thought_ms: 20_000, mentions: [], missions: [], lines_cut: 37,
      lines: Array.from({ length: 6 }, (_, index) => deskCall(0, `k${index}`, `hide agent show agent-${index + 40}`, "completed")), steps: {},
    },
  ];
}

/** Scene 8, working: the turn under way, its words so far, two calls folded, and the call that runs now in the working line. */
export function turnLineLive(now: number): { text: string; lines: DeskTurnLine[]; cut: number; mentions: []; missions: [] } {
  const text = "Drive에서 입문반 파일을 하나 찾았어요. 상위 폴더로 들어가 볼게요.";
  return {
    text,
    cut: 0,
    mentions: [],
    missions: [],
    lines: [
      deskCall(0, "l1", "hide agent list --json", "completed"),
      deskCall(0, "l2", "aside repl --account u2 \"await drive.search('입문반')\"", "completed"),
      deskCall(utf8(text), "l3", "aside repl --account u2 \"await page.goto(parent)\"", "in_progress", null, now - 80_000),
    ],
  };
}

/** Scene 2-1: asking how things go. Desk answers in words; only its own thread waiting on the operator comes as a card. */
export function statusItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 11, text: "지금 작업들 잘 되고 있어?", at_ms: at(now, 8), mentions: [] },
    {
      kind: "reply", missions: [], mentions: [chip(SESSIONS.recordNow), chip(SESSIONS.gallery)], agent: "claude", id: 12, at_ms: at(now, 8), state: "done", thought_ms: 5_000,
      text: "9개 중 **2개가 답을 기다리고**, 하나는 꼬일 수 있어요.\n\n- **꼬일 수 있어요** · @session(w1:record-now record-now)와 @session(w1:gallery 갤러리 캡처 비교)가 둘 다 `scripts/capture-gallery.mjs`를 고쳐요. 맞춰 줄까요?\n- **미션 판단** · Desk 1차가 1b를 공용 부품 머지 전에 시작할지 물어요.\n- **잘 돌고 있어요** · mention 버튼 정리(6/14), reel 자막 수정(mini) 외 4개. PR 1905는 초록이라 머지만 남았어요.", steps: {},
    },
    { kind: "job", id: 13, job_id: "gallery" },
    { kind: "user", id: 14, text: "응 맞춰줘", at_ms: at(now, 4), mentions: [] },
    letter(15, SESSIONS.recordNow, "fyi", "다크 출력은 dark/로 맞춰요", true),
    letter(16, SESSIONS.gallery, "fyi", "record-now가 같은 파일을 고쳐요, 먼저 받아서 하세요", false),
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 17, text: "양쪽에 알렸어요. 갤러리 캡처 비교는 아직 질문에 답을 기다리고 있어요.", at_ms: at(now, 4), state: "done", thought_ms: null, steps: {} },
  ];
}

/** The agent menu scene: a conversation that changed agents and then model. */
export function switchedItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 21, text: "오늘 끝난 거 정리해줘", at_ms: at(now, 30), mentions: [] },
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 22, text: "세 개 끝났어요: release 노트, 갤러리 비교, reel 자막. 갤러리 비교는 다크 캡처가 남았어요.", at_ms: at(now, 29), state: "done", thought_ms: null, steps: {} },
    { kind: "user", id: 24, text: "그럼 다크 캡처는 이어서 맡겨줘", at_ms: at(now, 20), mentions: [] },
    { kind: "reply", mentions: [], missions: [], agent: "codex", id: 25, text: "갤러리 비교 스레드에 다크 모드 캡처를 이어서 하라고 전했어요.", at_ms: at(now, 19), state: "done", thought_ms: null, steps: {} },
    { kind: "model", id: 26, model: "gpt-mini", effort: "medium" },
  ];
}

/** The @ menu scenes: a mention typed into the composer. */
export function mentionItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 31, text: "@session(agent-record-now record-now) 갤러리 숫자 줄인 거 다크에서도 확인해줘", at_ms: at(now, 6), mentions: [MENTIONS[0]!] },
    letter(32, SESSIONS.recordNow, "request", "갤러리 숫자 줄인 거 다크에서도 확인해줘", false),
  ];
}

/** The mission scene: the mission hand-off. */
export function missionItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 41, text: "Desk 1차를 미션으로 돌려줘", at_ms: at(now, 25), mentions: [] },
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 42, text: "Conductor 스레드를 띄워 미션으로 돌려요. 노드 여섯 개, PR 모드예요.", at_ms: at(now, 25), state: "done", thought_ms: null, steps: {} },
    { kind: "job", id: 43, job_id: "conductor" },
  ];
}

/** Claude's own answers to a shell command (its ACP adapter's names), as a card under 매번 물어보기 shows them. */
export const CLAUDE_OPTIONS: DeskOption[] = [
  { id: "allow-once", kind: "allow_once", name: "Yes" },
  { id: "allow-with-updates", kind: "allow_always", name: "Yes, and don't ask again for npm run commands" },
  { id: "reject", kind: "reject_once", name: "No" },
];

/** Claude's ways out of plan mode: several `항상 허용` answers, each shown by the agent's own name. */
export const PLAN_EXIT_OPTIONS: DeskOption[] = [
  { id: "exit-plan-auto", kind: "allow_always", name: "Yes, and use auto mode" },
  { id: "exit-plan-accept-edits", kind: "allow_always", name: "Yes, auto-accept edits" },
  { id: "exit-plan-default", kind: "allow_once", name: "Yes, manually approve edits" },
  { id: "reject", kind: "reject_once", name: "No" },
];

/** A waiting card under 매번 물어보기 (D-92, frame A2 가): a shell command with Claude's own answers. */
export const WAITING_CARD: Extract<DeskItem, { kind: "approval" }> = {
  kind: "approval", id: 55, card: "command", command: "npm run build", folder: "~/projects/herdr-ide/web", reason: null, state: "waiting",
  options: CLAUDE_OPTIONS, chosen: null, refusal: null,
};

/** A long line, which folds to two lines. */
export const LONG_CARD: Extract<DeskItem, { kind: "approval" }> = {
  kind: "approval", id: 57, card: "command",
  command: "pnpm --dir web exec vitest run src/DeskScreen.test.tsx src/desk.test.ts --reporter=dot && pnpm --dir web exec eslint src/components/desk src/DeskScreen.tsx --max-warnings 0 && node scripts/check-design-contract.mjs",
  folder: "~/projects/herdr-ide", reason: null, state: "waiting",
  options: CLAUDE_OPTIONS, chosen: null, refusal: null,
};

/** The lines of the card scene that change no state, and Desk's own approval card asked and answered. */
export function cardSceneItems(): DeskItem[] {
  return [
    { kind: "approval", id: 53, card: "command", command: "git worktree add ../desk-mention -b desk/mention-button", folder: "~/projects/herdr-ide", reason: "PR로 낼 일이라 새 worktree에서 하려고 해요.", state: "waiting", options: CLAUDE_OPTIONS, chosen: null, refusal: null },
    { kind: "approval", id: 54, card: "command", command: "git worktree add ../desk-mention -b desk/mention-button", folder: "~/projects/herdr-ide", reason: null, state: "allowed", options: CLAUDE_OPTIONS, chosen: "allow_once", refusal: null },
    WAITING_CARD,
  ];
}

/** The chat's other states (B5-B8, B11, B13-B15): approvals in each answer and every notice. */
export function stateItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 61, text: "mention 버튼 브랜치 정리하고 테스트 다시 돌려줘", at_ms: at(now, 9), mentions: [] },
    { kind: "approval", id: 62, card: "edit", command: "edit web/src/PaneHeader.tsx", folder: "~/projects/herdr-ide", reason: "hover 조건을 고쳐야 해요", state: "allowed", options: CLAUDE_OPTIONS, chosen: "allow_once", refusal: null },
    { kind: "approval", id: 63, card: "command", command: "rm -rf web/dist", folder: "~/projects/herdr-ide", reason: "빌드 결과를 지우고 새로 만들게요", state: "rejected", options: CLAUDE_OPTIONS, chosen: "reject_once", refusal: null },
    { kind: "approval", id: 64, card: "command", command: "pnpm --dir web test", folder: "~/projects/herdr-ide", reason: "테스트를 돌려 볼게요", state: "closed", options: CLAUDE_OPTIONS, chosen: null, refusal: null },
    { kind: "approval", id: 91, card: "command", command: "npm run test", folder: "~/projects/herdr-ide", reason: null, state: "allowed", options: CLAUDE_OPTIONS, chosen: "allow_always", refusal: null },
    { ...WAITING_CARD, id: 92, command: "hide agent archive agent-18301", state: "rejected", chosen: "reject_once", refusal: "대신 끝날 때까지 기다렸다가 보관해줘" },
    { kind: "user", id: 93, text: "대신 끝날 때까지 기다렸다가 보관해줘", at_ms: at(now, 2), mentions: [] },
    { kind: "model", id: 65, model: "sonnet", effort: "low" },
    { kind: "notice", id: 68, notice: "preparing", agent: "codex", detail: null },
    { kind: "notice", id: 69, notice: "install_failed", agent: "codex", detail: "네트워크에 연결할 수 없어요" },
    { kind: "notice", id: 70, notice: "login_needed", agent: "codex", detail: "codex login" },
    { kind: "notice", id: 71, notice: "host_stopped", agent: "claude", detail: null },
    { kind: "notice", id: 72, notice: "resume_failed", agent: "claude", detail: null },
    { kind: "notice", id: 74, notice: "turn_failed", agent: "claude", detail: null },
    { kind: "notice", id: 94, notice: "turn_failed", agent: "pi", detail: "Rate limit reached for anthropic/claude-sonnet-5-5" },
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 75, text: "정리하고 테스트를 다시 돌렸어요. 실패 하나는", at_ms: at(now, 1), state: "stopped", thought_ms: null, end: { reason: "interrupted", worked_ms: 25_000 }, steps: {} },
    { kind: "user", id: 76, text: "지금 돌고 있는 일들 어디까지 왔어요?", at_ms: at(now, 0), mentions: [] },
  ];
}

const text = (sessionUpdate: "user_message_chunk" | "agent_message_chunk" | "agent_thought_chunk", words: string): AcpSessionUpdate => ({ sessionUpdate, content: { type: "text", text: words } });
const call = (id: string, title: string, kind: "read" | "edit" | "execute", status: "completed" | "in_progress", extra: Record<string, unknown> = {}): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, title, kind, status, ...extra });
const hideCall = (id: string, command: string): AcpSessionUpdate => call(id, "Bash", "execute", "completed", { rawInput: { command } });

/** The gallery thread's first turn: the task Desk handed it, the light captures and its question. */
const GALLERY_FIRST_TURN: AcpSessionUpdate[] = [
  text("user_message_chunk", "gallery 캡처를 라이트·다크로 찍어서 나란히 비교해줘. 차이는 notes.md에 정리."),
  text("agent_thought_chunk", "capture-gallery.mjs가 테마를 하나만 받는다. 라이트부터 찍고 다크를 물어본다."),
  call("g-read", "scripts/capture-gallery.mjs", "read", "completed"),
  call("g-edit-1", "scripts/capture-gallery.mjs", "edit", "completed", { content: [{ type: "diff", path: "scripts/capture-gallery.mjs", oldText: "const out = dir", newText: "const out = `${dir}/light`" }] }),
  call("g-edit-2", "scripts/capture-gallery.css", "edit", "completed", { content: [{ type: "diff", path: "scripts/capture-gallery.css", oldText: "a", newText: "b" }] }),
  call("g-edit-3", "notes.md", "edit", "completed", { content: [{ type: "diff", path: "notes.md", oldText: null, newText: "# 갤러리 비교" }] }),
  call("g-run-1", "Bash", "execute", "completed", { rawInput: { command: "pnpm --dir web build" } }),
  call("g-run-2", "Bash", "execute", "completed", { rawInput: { command: "node scripts/capture-gallery.mjs --theme light" } }),
  call("g-run-3", "Bash", "execute", "completed", { rawInput: { command: "ls agents/runs/compare/light" } }),
  call("g-run-4", "Bash", "execute", "completed", { rawInput: { command: "du -sh agents/runs/compare" } }),
  hideCall("g-view-1", "hide file open agents/runs/compare/light/1.png"),
  hideCall("g-view-2", "hide file open agents/runs/compare/light/2.png"),
  hideCall("g-view-3", "hide file open agents/runs/compare/light/3.png"),
  text("agent_message_chunk", "라이트 캡처 6장을 찍었어요. 다크도 찍을까요?"),
];

const GALLERY_FIRST_PARTS: Record<string, ThreadHidePart> = {
  "g-view-1": { kind: "view", output: OUTPUTS.light1, view_id: null, target: "view:light1" },
  "g-view-2": { kind: "view", output: OUTPUTS.light2, view_id: null, target: "view:light2" },
  "g-view-3": { kind: "view", output: OUTPUTS.light3, view_id: null, target: "view:light3" },
};

/** Scene 4: the gallery thread at work on its second turn, its `hide` calls read into Hide's parts. */
export function galleryThread(): { updates: AcpSessionUpdate[]; parts: Record<string, ThreadHidePart> } {
  return {
    updates: [
      ...GALLERY_FIRST_TURN,
      text("user_message_chunk", "응 다크도"),
      call("g2-read", "capture-gallery.mjs", "read", "completed"),
      call("g2-edit", "scripts/capture-gallery.mjs", "edit", "completed", { content: [{ type: "diff", path: "scripts/capture-gallery.mjs", oldText: "const themes = [\"light\"]\nfor (const theme of themes) {", newText: "const themes = [\"light\", \"dark\"]\nconst out = `${dir}/${theme}`\nfor (const theme of themes) {" }] }),
      hideCall("g2-letter", "hide letter send record-now --intent dark-path --body …"),
      hideCall("g2-spawn", "hide agent spawn --parent here …"),
      call("g2-run", "Bash", "execute", "in_progress", { rawInput: { command: "node scripts/capture-gallery.mjs --theme dark" }, _meta: { hide: { at_ms: Date.now() - 12_000 } } }),
    ],
    parts: {
      ...GALLERY_FIRST_PARTS,
      "g2-letter": { kind: "letter", peer: SESSIONS.recordNow, body: "다크 캡처 경로가 바뀌어요", letterKind: "progress", target: "letter:record-now" },
      "g2-spawn": { kind: "spawn", session: SESSIONS.review, target: "spawn:review" },
    },
  };
}

/** Scene 7: the gallery thread done, its outputs at the end. */
export const GALLERY_DONE_THREAD: { updates: AcpSessionUpdate[]; parts: Record<string, ThreadHidePart> } = {
  updates: [
    ...GALLERY_FIRST_TURN,
    text("user_message_chunk", "응 다크도"),
    call("g3-edit", "scripts/capture-gallery.mjs", "edit", "completed", { content: [{ type: "diff", path: "scripts/capture-gallery.mjs", oldText: "a", newText: "b" }] }),
    call("g3-run", "Bash", "execute", "completed", { rawInput: { command: "node scripts/capture-gallery.mjs --theme dark" } }),
    text("agent_message_chunk", "라이트와 다크를 나란히 비교했어요. 차이는 세 곳이고 notes.md에 정리했어요."),
  ],
  parts: GALLERY_FIRST_PARTS,
};

/** Scene 5: record-now, asking to run a command. */
export const RECORD_THREAD: AcpSessionUpdate[] = [
  text("user_message_chunk", "갤러리 숫자 표시를 줄여 주세요"),
  call("r-edit-1", "web/src/gallery/Gallery.tsx", "edit", "completed", { content: [{ type: "diff", path: "web/src/gallery/Gallery.tsx", oldText: "{count} items", newText: "{count}" }] }),
  call("r-run-1", "Bash", "execute", "completed", { rawInput: { command: "pnpm --dir web test gallery" } }),
  text("agent_message_chunk", "갤러리 숫자 표시를 줄였어요. 다크 모드에서 다시 확인하려면 빌드를 지우고 새로 돌려야 해요."),
];

/** The Hide parts scene: a Conductor's thread, each `hide` call it made read into Hide's part. */
export function conductorThread(jobs: Record<string, DeskJob>): { updates: AcpSessionUpdate[]; parts: Record<string, ThreadHidePart> } {
  const plan = planFixture("running", Date.now());
  return {
    updates: [
      text("user_message_chunk", "Desk 1차를 미션으로 돌려줘"),
      text("agent_message_chunk", "계획을 올리고 @1a-desk-room에 첫 층을 맡길게요."),
      hideCall("h-plan", "hide task set …"),
      hideCall("h-spawn", "hide agent spawn --parent here …"),
      hideCall("h-letter", "hide letter send 1a-desk-room …"),
      hideCall("h-view", "hide browser open …"),
      hideCall("h-mission", "hide mission show …"),
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: "반영했어요. CI 기다리는 중\n실패하면 다시 알릴게요." }, _meta: { hide: { origin: "letter", from: "1a-desk-room" } } },
      text("agent_message_chunk", "1b가 끝나면 lane 노드를 띄울게요."),
    ],
    parts: {
      "h-plan": { kind: "plan", plan, target: "plan" },
      "h-spawn": { kind: "spawn", session: { name: jobs["1b"]!.title, mark: "going", agent_kind: jobs["1b"]!.agent_kind }, target: "spawn:1b" },
      "h-letter": { kind: "letter", peer: SESSIONS.room, body: "리뷰 지적 2개 반영해서 다시 올려줘", letterKind: "request", target: "letter:room" },
      "h-view": { kind: "view", output: OUTPUTS.galleryPage, view_id: null, target: "view:gallery-page" },
      "h-mission": { kind: "mission", mission: MISSION, target: "mission:gallery" },
    },
  };
}

/** The mission scene: the worker thread beside the map. */
export const WORKER_THREAD: AcpSessionUpdate[] = [
  { sessionUpdate: "user_message_chunk", content: { type: "text", text: "1b 스레드 화면을 맡아 주세요. 공용 부품은 shared PR에 있어요." }, _meta: { hide: { origin: "letter" } } },
  call("w-edit", "web/src/desk/ThreadView.tsx", "edit", "in_progress"),
];

/** A session of the `@` menu, under `parent` when it has one, its last request `minutes` ago. */
const menuSession = (now: number, id: string, name: string, agent_kind: string, mark: MentionSession["mark"], line: [project: string, branch: string | null, detail: string], minutes: number, parent: string | null = null): MentionSession => ({
  id, name, agent_kind, mark, detail: line[2], parent, project: line[0], branch: line[1], last_prompt_at_unix_ms: at(now, minutes),
});

/** The `@` menu's sessions (D-84): parents with their children, one asking under 프로젝트 패널 인터뷰 so that parent opens from the start. */
export function menuSessions(now: number): MentionSession[] {
  return [
    menuSession(now, "agent-interview", "프로젝트 패널 인터뷰", "claude", "turn", ["herdr-ide", "main", "빈 화면 시작 방식과 PR 머지 여부를 정해 주세요"], 3),
    menuSession(now, "agent-interview-draft", "인터뷰 초안", "claude", "turn", ["herdr-ide", "main", "질문 두 개 남았어요"], 4, "agent-interview"),
    menuSession(now, "agent-holder", "m21 holder-life", "claude", "going", ["herdr-ide", "main", "Conductor · 미션 2/4"], 1),
    menuSession(now, "agent-holder-life", "pane 보관 프로그램 수명", "claude", "going", ["herdr-ide", "m21-holder-life", "테스트 고치는 중"], 1, "agent-holder"),
    menuSession(now, "agent-holder-review", "리뷰", "claude", "quiet", ["herdr-ide", "m21-holder-life", "리뷰 끝, 지적 2개"], 12, "agent-holder"),
    menuSession(now, "agent-holder-verify", "verify", "codex", "quiet", ["herdr-ide", "m21-holder-life", "CI 21개 진행, 실패 없음"], 20, "agent-holder"),
    menuSession(now, "agent-planner", "desk-planner", "claude", "going", ["herdr-ide", "desk-lane", "작업 단계 3/5"], 2),
    menuSession(now, "agent-planner-design", "디자인 리뷰", "claude", "quiet", ["herdr-ide", "desk-lane", "proposal-v2 지적 정리"], 40, "agent-planner"),
    menuSession(now, "agent-planner-copy", "문구 정리", "codex", "going", ["herdr-ide", "desk-lane", "한국어 문구 고치는 중"], 5, "agent-planner"),
    menuSession(now, "agent-pr-review", "PR 리뷰 상태 표시", "claude", "waiting", ["herdr-ide", "pr-review-status", "CI 결과 기다리는 중"], 8),
    menuSession(now, "agent-pr-review-ci", "CI 다시 돌리기", "codex", "going", ["herdr-ide", "pr-review-status", "macOS 줄 기다리는 중"], 6, "agent-pr-review"),
    menuSession(now, "agent-carousel", "캐러셀 비교", "claude", "asleep", ["creator", "main", "세 안 렌더 끝, 고르기 기다림"], 90),
    menuSession(now, "agent-docs-review", "문서 리뷰", "codex", "quiet", ["creator", "main", "용어집 갱신 끝"], 60),
  ];
}

export const MENU_PROJECTS: MentionProject[] = [
  { id: "~/projects/herdr-ide", name: "herdr-ide", sessions: ["w1:mention", "w1:gallery", "w1:release", "w1:record", "w1:1b"] },
  { id: "~/projects/creator", name: "creator", sessions: ["w1:reel", "w1:cover"] },
];

export function enteredSessions(now: number): MentionSession[] {
  return [
    menuSession(now, "agent-record-now", "record-now", "codex", "going", ["herdr-ide", "record-now", "작업 중"], 2),
    menuSession(now, "agent-mention", "mention 버튼 정리", "claude", "going", ["herdr-ide", "mention-button", "작업 단계 6/14"], 4),
    menuSession(now, "agent-gallery", "갤러리 캡처 비교", "claude", "turn", ["herdr-ide", "gallery-capture", "질문"], 7),
    menuSession(now, "agent-plan", "단계별 위임", "codex", "waiting", ["herdr-ide", "main", "대기 · 미션 1/3"], 15),
    menuSession(now, "agent-release", "release 노트 초안", "claude", "done", ["herdr-ide", "main", "끝남"], 30),
  ];
}

/** The composer-with-chips scene (D-85, B49): a session chip and a project chip in the words, and the same words sent. */
export const CHIP_SESSION = { kind: "session" as const, id: "w138:p2", name: "프로젝트 패널 결과 구현", mark: "going" as const, agent_kind: "claude" };
export const CHIP_PROJECT = { kind: "project" as const, id: "~/projects/herdr-ide", name: "herdr-ide" };
export const CHIP_TEXT = "@session(w138:p2 프로젝트 패널 결과 구현) 마무리하고, 끝나면 @project(~/projects/herdr-ide herdr-ide)에 PR 올려줘";

export function chipItems(now: number): DeskItem[] {
  return [{ kind: "user", id: 51, text: "@session(w138:p2 프로젝트 패널 결과 구현) 테스트 다시 돌려줘, @project(~/projects/herdr-ide herdr-ide) 기준으로", at_ms: at(now, 2), mentions: [CHIP_SESSION, CHIP_PROJECT] }];
}

/** The 결과물 기준 scene: a session's View list, and what Desk keeps of it. */
export const SESSION_VIEWS: { label: string; kind: SessionViewKind }[] = [
  { label: "compare.png", kind: "image" },
  { label: "localhost:5173/gallery", kind: "page" },
  { label: "notes.md", kind: "markdown" },
  { label: "PR 1902", kind: "pr" },
  { label: "capture-gallery.mjs", kind: "code" },
  { label: "PaneHeader.tsx diff", kind: "diff" },
  { label: "verify-web.log", kind: "log" },
];

/**
 * The chips scene (D-86, B50, mockup 5): a status answer naming more sessions
 * than the old cap of 16, grouped by project, one of them no longer listed,
 * with every listed one's card as its hover card reads it.
 */
export function chipsScene(now: number): { items: DeskItem[]; facts: ReadonlyMap<string, SessionFacts>; open: string } {
  const job = base(now);
  type Named = { name: string; kind: string; mark: RowMark | null; project?: string; branch?: string; extra?: Partial<DeskJob>; parent?: string; minutes?: number };
  const groups: { title: string; project: string; lines: { label: string; sessions: Named[] }[] }[] = [
    { title: "herdr-ide", project: "herdr-ide", lines: [
      { label: "Desk 설계", sessions: [
        { name: "desk-planner", kind: "claude", mark: "going", branch: "desk/planner", extra: { now: "D-86 카드 문구 다듬는 중", plan: { done: 2, total: 4 } }, minutes: 21 },
        { name: "desk-conductor", kind: "claude", mark: "quiet", extra: { activity: "done", summary: "미션 노드 넷 시작함", mission: MISSION }, parent: "desk-planner", minutes: 40 },
        { name: "desk-design-critic", kind: "claude", mark: "quiet", extra: { activity: "done", summary: "목업 5번 승인 의견" }, parent: "desk-planner", minutes: 33 },
      ] },
      { label: "startup 적용", sessions: [
        { name: "cf-startup-apply", kind: "claude", mark: "quiet", extra: { activity: "done", summary: "Cloudflare 신청서 냈어요", pull_requests: [{ number: 1918, state: "merged" }] }, minutes: 95 },
        { name: "gcp-startup-apply", kind: "claude", mark: "asleep", extra: { activity: "sleeping" }, minutes: 180 },
      ] },
      { label: "agent journey", sessions: [
        { name: "agent-journey", kind: "codex", mark: "going", branch: "journey-agy", extra: { now: "Linux e2e 결과 기다리는 중", plan: { done: 3, total: 5 }, pull_requests: [{ number: 1921, state: "pending" }], outputs: [OUTPUTS.compareLight, OUTPUTS.notes] }, parent: "agent-14586", minutes: 14 },
        { name: "journey-impl", kind: "claude", mark: "going", branch: "journey-agy", extra: { now: "agy 핀 고정 확인" }, parent: "agent-journey", minutes: 9 },
        { name: "agent-14586", kind: "claude", mark: "turn", extra: { activity: "asking", ask: "question", question: "Windows 칸은 다음 PR로 미룰까요?" }, minutes: 3 },
      ] },
      { label: "메모리 승격 3건", sessions: [
        { name: "memory-promote-m400", kind: "claude", mark: "quiet", extra: { activity: "done", summary: "AGENTS.md로 옮김" }, minutes: 50 },
        { name: "m252", kind: "claude", mark: "quiet", extra: { activity: "done", summary: "카드 합침" }, minutes: 52 },
        { name: "m349", kind: "claude", mark: null },
      ] },
      { label: "CI 정리", sessions: [
        { name: "flaky-web-top", kind: "codex", mark: "going", branch: "fix/flaky-web", extra: { now: "tab-wait 도우미로 8개 옮기는 중" }, minutes: 27 },
        { name: "macos-queue", kind: "codex", mark: "quiet", extra: { activity: "done", summary: "패키지 빌드 7분으로" }, minutes: 70 },
        { name: "premerge-lock", kind: "claude", mark: "waiting", extra: { now: "앞 PR 머지 기다림" }, minutes: 18 },
        { name: "nightly-triage", kind: "claude", mark: "going", extra: { now: "어젯밤 실패 둘 읽는 중" }, minutes: 6 },
      ] },
    ] },
    { title: "creator", project: "creator", lines: [
      { label: "캐러셀 비교", sessions: [
        { name: "carousel-astra", kind: "codex", mark: "asleep", extra: { activity: "sleeping" }, minutes: 120 },
        { name: "carousel-fable", kind: "claude", mark: "asleep", extra: { activity: "sleeping" }, minutes: 121 },
        { name: "carousel-opus", kind: "claude", mark: "asleep", extra: { activity: "sleeping" }, minutes: 122 },
      ] },
      { label: "릴스", sessions: [
        { name: "reel-captions", kind: "codex", mark: "going", extra: { now: "자막 타이밍 맞추는 중", outputs: [OUTPUTS.light1] }, minutes: 11 },
        { name: "reel-thumbnail", kind: "claude", mark: "turn", extra: { activity: "asking", ask: "question", question: "3안 중 어느 것?" }, minutes: 4 },
        { name: "reel-caption-post", kind: "claude", mark: "quiet", extra: { activity: "done", summary: "캡션 초안 둘" }, minutes: 44 },
      ] },
    ] },
  ];
  const pane = (name: string) => `g:${name}`;
  const every = groups.flatMap((group) => group.lines.flatMap((line) => line.sessions.map((session) => ({ ...session, project: group.project }))));
  const ref = (named: Named): DeskSessionRef => ({ name: named.name, mark: named.mark, agent_kind: named.kind, pane_id: pane(named.name) });
  const facts = new Map<string, SessionFacts>();
  for (const named of every) {
    if (named.mark === null) {
      facts.set(pane(named.name), { listed: false, pane_id: null, name: null, mark: null, agent_kind: null, card: null, since: null, parent: null, record: null });
      continue;
    }
    const card = job(named.name, named.name, {
      pane_id: pane(named.name), agent_kind: named.kind, mark: named.mark,
      project: { workspace_id: named.project, label: named.project ?? "" },
      location: named.branch ? { kind: "worktree", label: named.branch } : { kind: "checkout", label: named.project ?? "" },
      ...named.extra,
    });
    const parent = every.find((one) => one.name === named.parent);
    facts.set(pane(named.name), { listed: true, pane_id: pane(named.name), name: named.name, mark: named.mark, agent_kind: named.kind, card: { ...card, mark: named.mark }, since: at(now, named.minutes ?? 1), parent: parent ? ref(parent) : null, record: null });
  }
  const token = (named: Named) => `@session(${pane(named.name)} ${named.name})`;
  const text = [
    `지금 ${every.length}개 세션이 돌고 있어요. 프로젝트별로 묶으면:`,
    ...groups.flatMap((group) => [`\n**${group.title}**\n`, ...group.lines.map((line) => `- **${line.label}:** ${line.sessions.map(token).join(" ")}`)]),
  ].join("\n");
  const items: DeskItem[] = [
    { kind: "user", id: 1, text: "지금 돌고 있는 세션 프로젝트별로 정리해줘", at_ms: at(now, 1), mentions: [] },
    { kind: "reply", missions: [], agent: "claude", id: 2, text, at_ms: at(now, 1), state: "done", thought_ms: 6_000, mentions: every.map((named) => ({ pane_id: pane(named.name), name: named.name, agent_kind: named.mark === null ? null : named.kind, mark: named.mark })), steps: {} },
  ];
  return { items, facts, open: pane("agent-journey") };
}

/**
 * The ended scene (frame K): an answer naming a session whose pane is gone
 * but whose record Hide keeps, open beside Desk read-only, and one with no
 * record left, dimmed and unpressable.
 */
export function endedScene(now: number): { items: DeskItem[]; facts: ReadonlyMap<string, SessionFacts>; record: DeskRecord } {
  const record: DeskRecord = {
    pane_id: "w1:release-notes", session: { device_id: "local", agent: "claude", session_id: "s-release-notes" }, agent_kind: "claude",
    title: "1.2.12 릴리스 노트 정리", started_at_unix_ms: at(now, 26 * 60), ended_at_unix_ms: at(now, 22 * 60), line: "릴리스 노트 초안 올리고 끝냄",
    pull_requests: [{ number: 2914, state: "merged" }], cwd: "/Users/me/projects/herdr-ide", path: null, project: "herdr-ide", thread: true,
  };
  const facts = new Map<string, SessionFacts>([
    [record.pane_id, { listed: false, pane_id: record.pane_id, name: record.title, mark: null, agent_kind: record.agent_kind, card: recordCard(record), since: record.ended_at_unix_ms, parent: null, record }],
    ["w1:old-probe", { listed: false, pane_id: null, name: null, mark: null, agent_kind: null, card: null, since: null, parent: null, record: null }],
  ]);
  const items: DeskItem[] = [
    { kind: "user", id: 1, text: "어제 릴리스 노트 세션 어떻게 끝났어?", at_ms: at(now, 2), mentions: [] },
    { kind: "reply", missions: [], agent: "claude", id: 2, text: `@session(${record.pane_id} ${record.title})은 초안을 올리고 끝났어요. 그 PR은 머지됐어요. 그 전에 돌던 @session(w1:old-probe old-probe)는 기록이 남아 있지 않아요.`, at_ms: at(now, 2), state: "done", thought_ms: 4_000, mentions: [
      { pane_id: record.pane_id, name: record.title, agent_kind: null, mark: null },
      { pane_id: "w1:old-probe", name: "old-probe", agent_kind: null, mark: null },
    ], steps: {} },
  ];
  return { items, facts, record };
}

/**
 * Doop frame Q 가: Desk's answer that sums up the missions in a table and a
 * list item, each mission drawn once, on one line, in its name's place. The
 * missions are the mission scene's one, copied with other names, states and
 * counts, so their cells read as the store's.
 */
export function missionLayoutScene(base: Mission, now: number): { missions: Mission[]; items: DeskItem[] } {
  const like = (status: string) => base.nodes.find((node) => node.status === status) ?? base.nodes[0]!;
  const nodes = (done: number, working: number, planned: number) => [
    ...Array.from({ length: done }, () => like("done")),
    ...Array.from({ length: working }, () => like("working")),
    ...Array.from({ length: planned }, () => like("planned")),
  ].map((node, index) => ({ ...node, key: `n${index}`, title: `n${index}`, depends_on: [] }));
  const mission = (id: string, title: string, status: Mission["status"], drawn: Mission["nodes"], decision: string | null = null): Mission => ({ ...base, id, title, status, nodes: drawn, decision, question: null, delay: null });
  const missions = [
    mission("mission-101", "Desk 2차 · 옆 세션과 뜨는 탭 패널", "running", nodes(25, 3, 2)),
    mission("mission-63", "안드로이드 앱 출시", "running", nodes(8, 1, 1)),
    mission("mission-105", "Phase 1 같이 보기 · 폴더 장부 읽기와 엮기", "planning", nodes(0, 0, 4)),
    mission("mission-58", "에이전트별 편지 알림 지원표", "running", nodes(6, 0, 1), "지원표에 Pi를 넣을까요?"),
    mission("mission-90", "CI 속도 · Windows는 머지 뒤, Linux는 나눠 돌리기", "running", nodes(3, 0, 1), "Linux 나눔을 4개로 할까요?"),
    mission("mission-70", "flaky·CI 정리", "merge_wait", nodes(19, 0, 0), "머지할까요?"),
    mission("mission-98", "체험판 5개 한도 · 메일과 메신저를 배포에서만 한 서비스로", "merge_wait", nodes(1, 0, 0), "머지할까요?"),
  ];
  const named = (id: string) => `@mission(${id} ${missions.find((one) => one.id === id)!.title})`;
  const rows = [["mission-101", "running", "슬래시 메뉴 및 창 리디자인"], ["mission-63", "running", "Play Console 조직 계정 가입"], ["mission-105", "planning", "Phase 1 같이 보기 구현"], ["mission-58", "running", "지휘 세션 없음"], ["mission-90", "running", "지휘 세션 없음"]];
  const text = [
    "현재 이 Mac에서 에이전트 세션 약 40개가 돌고 있고, 진행 중인 미션은 5개입니다. 그중 3개에는 지휘 세션이 붙어 있습니다.",
    "## 미션",
    ["| 미션 | 상태 | 지휘 세션 |", "| --- | --- | --- |", ...rows.map(([id, state, conductor]) => `| ${named(id!)} | ${state} | ${conductor} |`)].join("\n"),
    `- **머지 대기:** ${named("mission-70")}, ${named("mission-98")}`,
  ].join("\n\n");
  return {
    missions,
    items: [
      { kind: "user", id: 51, text: "현재 돌고 있는 애들 지금 뭐뭐 있는지 + 미션도 같이 정리해줘", at_ms: at(now, 2), mentions: [] },
      { kind: "reply", mentions: [], missions: missions.map(({ id, title }) => ({ id, title })), agent: "claude", id: 52, text, at_ms: at(now, 1), state: "done", thought_ms: 20_000, steps: {} },
    ],
  };
}
