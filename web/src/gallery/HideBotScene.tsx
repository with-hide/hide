// Hide Bot's threads from the store (PRD hide-bot-threads, Doop frames ①-⑦):
// the real room, sidebar rows and settings over the sections the core sends,
// in the wire's own shape. A thread's page is answered here, as the core
// answers `desk_thread_call` `read`; nothing leaves the page.

import { EMPTY_GALLERY_SCOPE } from "./agentScopes";
import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { DeskScreen } from "../DeskScreen";
import { SidebarTopLine } from "../components/sidebar-header";
import { SidebarBots } from "../components/sidebar-bots";
import { SCENE_TILES } from "./botFixtures";
import { SidebarDeskAskRow, SidebarDeskThreadRow } from "../components/sidebar-desk-ask-row";
import { ThreadDeleteDialog } from "../components/desk/thread-row-menu";
import { TooltipProvider } from "../components/ui/tooltip";
import type { DeskItem, DeskJob } from "../desk";
import { configureDeskThreadCalls, receiveDeskThreadResult, type DeskThreadCall } from "../deskThreadCall";
import { DEFAULT_BOT, openBot, openPage, openSettings, openThread, DESK_ROOM_CLOSED, selectTab } from "../deskRoom";
import { botBox, EMPTY_BOX } from "../deskBoxes";
import type { DeskQuote } from "../deskQuote";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { BotsTab } from "../settings/BotsTab";
import type { BotWeek } from "../generated/hided-ws";
import type { AgentRow, Automation, DeskBot, DeskBotPart, DeskContextUsage, DeskGlanceFile, DeskOutput, DeskOutsidePlace, DeskSection, DeskThreadChildSession, DeskThreadMade, DeskThreadAsk, DeskThreadPage, DeskThreadProject, DeskThreadRow, DeskThreadsSection, Mission, SessionPull } from "../snapshot";
import { NOTHING_UNDER_WAY } from "../pairing";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { AGENTS, CLAUDE_OPTIONS, MISSION, OUTPUTS, storyJobs } from "./deskSceneData";
import { fixtureAsks, missionFixture } from "./MissionScene";
import { agent } from "./sceneData";
import { galleryAgentState } from "./agentStates";

export const HIDE_BOT_SCENES = [
  { state: "list", label: "① Hide's conversation: each request and the answer its thread started from, the thread's line under it, one state each (D-30); the head's counts" },
  { state: "thread", label: "② A thread at the right: its two-row head, then its first post and replies (B12-B14; final.html ⑦); its reply box shows its session's context, 5%, the amounts on hover" },
  { state: "context-near", label: "A thread whose session context is past 80%: its reply box's ring and percent in the warning colour (operator 2026-12-05, A1)" },
  { state: "compaction", label: "A bot reply split by the compaction divider, with its own message head on each side" },
  { state: "tabs", label: "③ A thread with many sessions: its head's second row gathers their 뷰, missions and PRs after 작업공간 ↗, 답글 n · time at its right (PRD Hide Bot 2 B47; final.html ⑦)" },
  { state: "workspace", label: "③ A thread whose sessions stand in the Workspace: 작업공간 ↗ led by one mark per session, working, the operator's turn, at rest; the marks under the pointer list each session's name and state (final.html ⑥⑦)" },
  { state: "asking", label: "④ A thread that asks: the card waits in its replies (B53)" },
  { state: "mission-asks", label: "미션이 묻는 것 (with-hide/hide issue 3802 ①): the mission its session conducts asks over the thread's box, a long question and two long choices wrapped whole, the first marked 추천, 직접 답하기 under them, and the file and page the question shows as the mission screen's 볼 자료 rows, one not looked at, one closed (operator decision 2026-12-09)" },
  { state: "mission-net", label: "미션 안전망 (mission-144 E1, E2): the thread's mission card holds the safety net after thread #86 got it first, `Conductor에게 다시 맡기기` and each held step's `⋯`, as the map's 내 차례 draws it" },
  { state: "mission-merge", label: "머지 대기 with the remaining pull request on the thread’s end card" },
  { state: "mission-done", label: "미션 완료 (with-hide/hide issue 3802 ②, mission-149): the operator's answer as the conversation's one line `M140 물음: … → 나: …`, where it was given, with the bot's reply after it, then the completion card with what waits to merge, 보고서 보기 and PR 목록" },
  { state: "child-work", label: "줄 아래 일하는 것 (operator 2026-12-10, child-working-9 B): sessions at work, a mission running, a mission and sessions, a session asking for approval, a mission's turn, a merge wait, the bot thinking over a session, and a thread whose work all ended" },
  { state: "running", label: "도는 중 (mission-135 running-tray-bot): a thread whose session still works and whose agent still runs a subagent and a background command, one line in the tray over its box, unfolded a row each" },
  { state: "connection", label: "외부 연결 ③: a local post marked 나 · Muse에서 beside a thread Hermes opened from outside, its posts under Hermes and 외부 연결, its question answered by Hermes and the approval saying only Hide answers it (PRD external-connections B11-B13; final3.html ③)" },
  { state: "room-quote", label: "인용해 말하기 (mission-135): thread 43's last reply quoted over the conversation's box with the thread's band and ✕, the box taking the keyboard" },
  { state: "delete-plain", label: "스레드 지우기 (with-hide/hide issue 3784): a thread that started no session, one 지우기 and nothing running on" },
  { state: "delete-sessions", label: "스레드 지우기: sessions the thread started (issue 3784)" },
  { state: "waiting", label: "⑤ A post waiting for a seat, 취소 on its row, its words over the reply box (B21, B24)" },
  { state: "blocked", label: "⑤ A thread whose agent is signed out: read only, a line to Settings › Agents (B31)" },
  { state: "needs-you", label: "⑦ The sidebar: the Hide Bot row's dot, two threads that ask in 내 차례 (B10, B54), a read line resting, a reply to read and two threads at work (operator 2026-12-11)" },
  { state: "settings", label: "⑥ Settings › 봇: the line naming the bots, the Hide Bot switch, where tasks run and the conversation cap, no limit by default (B27; PRD external-connections B43; mission-135)" },
  { state: "projects-1", label: "⑫ 1 / 개요 A: start folder creator; only the thread that also touched hide-app names it with +; 개요 stands creator first with 시작 폴더, its sessions, files and newest threads, then hide-app with its session and mission" },
  { state: "projects-2", label: "⑫ 2: Hide with no start folder; each row names every project it worked in, 개요 ends with 프로젝트 없음" },
  { state: "projects-3", label: "⑫ 3: moved from creator to hide-app; old threads keep creator, 시작 폴더 moves to hide-app even with fewer threads" },
  { state: "projects-4", label: "⑫ 4: creator removed from Hide; it stays recorded, dimmed, its 📁 off, and new threads start with no project" },
  { state: "projects-new", label: "개요 B: a new bot's start folder with nothing yet says where a post starts" },
  { state: "projects-none", label: "개요 C: a bot with no start folder works as well; its threads stand under 프로젝트 없음" },
  { state: "bot-settings", label: "⑪ ③: ⚙ bot settings at the room's right under ‹ 개요, 시작 폴더 (선택) with its one line" },
  { state: "bot-settings-gone", label: "⑪ ③ / ⑫ 4: the settings of a bot whose start folder Hide no longer lists" },
  { state: "files-tab", label: "파일 탭 (Doop 22 P1, 3, 23): 프로젝트 3, creator unfolded with 시작 폴더 and its tree, hide-app folded with its threads' number, old-site's folder gone (폴더 없음), 프로젝트 추가, 볼 것 with each file's mark, two screenshots cut in the middle, and #n; 구성안.md open under its project path, 서식/원문, copy and the thread that opened it (mission-168)" },
  { state: "files-looks", label: "파일 탭 볼 것 (operator 2026-12-20): the conversation's page (대화) and a thread's page not looked at first, each with the 볼 것 dot, then the ones looked at dimmed" },
  { state: "files-folded", label: "파일 탭, its list folded (operator 2026-12-20): the rail's unfold, the folder and 볼 것 with its count and dot, the open file taking the width" },
  { state: "files-dot", label: "스레드 탭 in front while the conversation opened a page not looked at: 파일's mark carries the 볼 것 dot (operator 2026-12-20)" },
  { state: "files-none", label: "파일 탭, no project (Doop 22): 시작 폴더 정하기 and 볼 것 alone (mission-168)" },
  { state: "overview-first", label: "파일 탭 ②: a first bot with no start folder; with nothing open the tab says what one does and offers 시작 폴더 정하기, whose menu lists Hide's projects and 프로젝트 추가… (mission-134, mission-168)" },
  { state: "overview-zero", label: "파일 탭 ⑤: no project in Hide; the button is 프로젝트 추가, which opens Add a project for this bot (mission-134, mission-168)" },
  { state: "overview-connections", label: "개요 탭의 바깥에서 온 대화: Hermes connected with no talk yet, its last use beside it, and a code that waits for its AI (PRD external-connections B1, B5; mission-168 frame 17)" },
  { state: "overview-busy", label: "개요 탭 (Doop 17): 지금 n, the next automation's card, 바깥에서 온 대화 with Hermes and a waiting code, 최근 7일 at the foot (mission-168)" },
  { state: "automations-tab", label: "자동화 탭 (Doop 8): 자동화 n, ＋ 새 자동화, a card per automation with its switch, last run and thread, next time, 지금 실행 and ⋯; the paused one dimmed (mission-168)" },
  { state: "overview-week", label: "개요 › 최근 7일: the week's amount, days, four figures, by model, by project and the costliest threads (mission-134, Doop dneUQ8rc5r)" },
  { state: "overview-now", label: "개요 at its top (contract B19): the head's one pill, ● 2 ● 1 ● 2, and the same threads unfolded in 내 차례, 읽을 것 and 작업 중, the core's groups in the sidebar's order" },
  { state: "overview-idle", label: "개요 with nothing going on: 최근 스레드, the three that moved last and 모두 n (operator 2026-12-22); no session in seven days; 다음 자동화 with its line and ＋, 최근 7일 dimmed with example figures (mission-134)" },
] as const;

type SceneState = (typeof HIDE_BOT_SCENES)[number]["state"];

const MINUTE = 60_000;
const noop = () => undefined;

function row(number: number, now: number, text: string, extra: Partial<DeskThreadRow> = {}): DeskThreadRow {
  const at = now - (60 - number) * MINUTE;
  return {
    number, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: extra.preview ? at : undefined, agent: "claude",
    title: text.split("\n")[0]!, text, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1,
    bot: "hide", projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at, ...extra,
  };
}

/** The thread whose finished reply no window has read, in 읽을 것 with the View its bot opened (mission-132 bot-reads). */
const READ_THREAD = 4;
const readRow = (now: number) => row(READ_THREAD, now, "3장 슬라이드 정리해줘", { unread: true, mark: "done", replies: 1, preview: { kind: "text", text: "3장을 12장으로 줄였어요" } });
const WORK_ROWS = (now: number) => [
  // The bot answering in its room: its conversation is the bot's own work, named by the bot alone (operator 2026-12-18).
  row(ROOM_CONVERSATION, now, "Hide", { state: "thinking", mark: "going", sessions: 0, source: "conversation", bot: "hide", last_at_unix_ms: now - MINUTE, moved_at_unix_ms: now - MINUTE }),
  row(41, now, "로그인 화면 다크 모드 깨지는 거 고쳐 줘", { state: "thinking", mark: "going", sessions: 0 }),
  row(42, now, "1.4.3 릴리스 노트 PR 올려 줘", { state: "working", mark: "waiting", sessions: 1, running: 1, replies: 1 }),
  // A thread that handed a mission off stands for it, wearing its chip (mission-147).
  row(44, now, "Hide mission 다중 레포 지원 PRD", { state: "working", mark: "waiting", sessions: 1, running: 3, replies: 2, row_missions: [WORK_MISSION] }),
];
/** Of the sidebar's lines above, an automation repeats the one to read, and the bot follows one at work up once (operator 2026-12-23). */
const LINE_AUTOMATIONS = (now: number) => [
  { id: "a-slides", name: "3장 슬라이드 정리", schedule: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: now + 60 * MINUTE, thread: { number: READ_THREAD, bot: "hide", state: "done" } },
  { id: "a-notes", name: "릴리스 노트 PR 확인", schedule: { kind: "once", date: "2026-12-24", time: "09:00" }, next_run_at_unix_ms: now + 60 * MINUTE, thread: { number: 42, bot: "hide", state: "working" } },
] as Automation[];
/** The default bot's lasting conversation, numbered past every thread as the core numbers it. */
const ROOM_CONVERSATION = 4503599627370496;
/** The mission thread 44 handed off, which its row in 작업 중 stands for (mission-147). */
const WORK_MISSION = "mission-145";
const workMission = (now: number): Mission => ({ ...missionFixture("running", now).mission, id: WORK_MISSION, title: "mission 여러 repo · 작업마다 repo 지정", device_id: "local" });
const READ_FILE: DeskGlanceFile = { id: "read-view", kind: "page", label: "chapter3.html", thumb: null, seen: false, pr_state: null, device_id: "local", checkout: "/work/lecture", path: "/work/lecture/chapter3.html", url: null, pane_id: null, thread: READ_THREAD, bot: "hide", opened_at_unix_ms: null };

/** Thread 43's last reply as `인용해 말하기` quotes it over the conversation's box (mission-135). */
const ROOM_QUOTE = (now: number): DeskQuote => ({ item: 9, who: "Hide", at_ms: new Date(now).setHours(20, 41, 0, 0), line: "다크 모드도 찍을까요, 라이트만 볼까요?", thread: 43 });

/** The room's posts: one of each state the list draws, a question and a reply no window has read, each on its dot's wash (a question's warning, a finished reply's green), and a reply unread while its session works without it (issue 3819), a post with files (F1), and answers by three agents, each its badge on the bot's face (Doop `가독성 (Slack처럼) 12-03` C). */
function rows(now: number): DeskThreadRow[] {
  const file = (name: string, bytes: number) => ({ name, bytes, path: `/state/desk-attachments/${name}` });
  return [
    row(41, now, "release 노트 초안 써 줘", { replies: 2, sessions: 1, preview: { kind: "text", text: "초안을 notes.md에 썼어요. **표현**만 한 번 봐 주세요." }, summary: "notes.md에 초안을 씀 · 표현 검토 부탁" }),
    row(42, now, "mention 버튼 정리하고 PR까지 올려 줘", { replies: 3, sessions: 2, state: "working", unread: false, mark: "waiting", preview: { kind: "job", job_id: "mention" } }),
    row(43, now, "갤러리 캡처 라이트·다크로 비교해 줘", { replies: 4, sessions: 1, state: "asking", unread: true, mark: "turn", preview: { kind: "text", text: "다크 모드도 찍을까요, 라이트만 볼까요?" }, summary: "다크 모드도 찍을지 정해 주세요" }),
    row(44, now, "어제 머지된 PR 요약해 줘", { replies: 1, sessions: 0, unread: true, mark: "done", agent: "codex", preview: { kind: "text", text: "## 어제 머지된 PR은 6개예요. 대부분 Hide Bot 화면 정리예요." } }),
    row(45, now, "record-now 다시 돌려 봐", { agent: "codex", state: "thinking", mark: "going" }),
    row(46, now, "reel 자막 타이밍 맞춰 줘", { state: "waiting", wait: 1, mark: "waiting" }),
    row(47, now, "이게 뭔지 읽어봐", { replies: 1, files: 4, agent: "agy", attachments: [file("IMG_2041.jpg", 482_113), file("계약서.pdf", 96_420), file("notes.md", 1_204)], preview: { kind: "text", text: "부동산 담보대출 준비서류 안내표예요." }, summary: "담보대출 준비서류 안내표를 읽어 정리함" }),
    row(48, now, "온보딩 문구 두 안 비교해 줘", { replies: 2, state: "asking", mark: "turn", mark_read: true, preview: { kind: "text", text: "A안과 B안 중 어느 쪽으로 갈까요?" }, summary: "A안과 B안 중 고르기" }),
  ];
}

/** The bot's lasting conversation: each thread's request, then the answer it was started from. */
const TALK = 4_503_599_627_370_497;
const askItem = (thread: number) => thread * 2 - 1;
const answerItem = (thread: number) => thread * 2;
const talkRow = (at: number, bot: string): DeskThreadRow => ({ ...row(TALK, at, ""), bot, at_unix_ms: at, last_at_unix_ms: at, source: "conversation" });
function talkPage(list: readonly DeskThreadRow[], bot: string): DeskThreadPage | null {
  const said = list.flatMap((one): DeskItem[] => [
    { kind: "user", id: askItem(one.number), text: one.text, at_ms: one.at_unix_ms, mentions: [], attachments: one.attachments },
    { kind: "reply", id: answerItem(one.number), agent: "claude", text: "스레드에서 볼게요.", at_ms: one.at_unix_ms + MINUTE / 2, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
  ]);
  const [head, ...items] = said;
  if (head?.kind !== "user") return null;
  return {
    row: talkRow(head.at_ms, bot), agent: "claude", model: null, effort: null, head: { item: head.id, text: head.text, mentions: [], attachments: head.attachments ?? [], at_unix_ms: head.at_ms, author: { kind: "operator" } }, items, more: false,
    queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [], profile: null,
  };
}

/** Answers the window's reads as the core does: the conversation's page, and thread `opened`'s. */
function answerReads(list: readonly DeskThreadRow[], bot: string, opened: (() => DeskThreadPage) | null, number: number | null): void {
  configureDeskThreadCalls((event) => {
    const { request_id, call } = (event as unknown as { payload: { request_id: string; call: DeskThreadCall } }).payload;
    const asked = "read" in call && "thread" in call.read ? call.read.thread : null;
    const value = asked === TALK ? talkPage(list, bot) : asked !== null && asked === number && opened ? opened() : null;
    queueMicrotask(() => receiveDeskThreadResult(value ? { request_id, ok: true, value } : { request_id, ok: false, code: "thread_not_found" }));
    return true;
  });
}

/**
 * The section a core would send for `list`: each thread in the one group the core puts it in (its 내 차례 line, then a
 * reply to read, then work; `compose_desk_threads` in `hide-core/src/runtime/desk/threads.rs`), as the scene's stand-in for it.
 */
function section(posts: DeskThreadRow[], asks: DeskThreadAsk[] = [], bot: string = DEFAULT_BOT, parts: DeskBotPart[] = [], outside: DeskOutsidePlace[] = []): DeskThreadsSection {
  const list = posts.map((one) => ({ ...one, origin: { conversation: TALK, item: answerItem(one.number), opened_by: "bot" as const, asked_in: "conversation" as const } }));
  const asking = asks.map((ask) => ask.thread);
  const reads = list.filter((one) => !asking.includes(one.number) && (one.mark === "done" || one.mark === "unread")).map((one) => one.number);
  const active = list.filter((one) => ["thinking", "waiting", "working"].includes(one.state) && !reads.includes(one.number)).map((one) => one.number);
  const counts = { asking: asking.length, reads: reads.length, active: active.length };
  return {
    bots: [{ bot, conversation: list.length === 0 ? null : talkRow(list[0]!.at_unix_ms, bot), unread: list.some((one) => one.unread), turn: asking.length > 0, counts, more: false, parts, listed: list.length, outside, desk: TALK, rows_rev: 1, opened: { room: list.length, automation: 0, outside: 0 }, outside_unread: false }],
    rows: list, more: true, live_rows: [], live_more: 0, sweep_rev: 0,
    counts,
    asking, active, reads,
    unread: list.some((one) => one.unread), asks, unreadable: false, sources: [], resting: [],
  };
}

const DESK: DeskSection = {
  selection: { agent: "claude", model: null, effort: null },
  agents: AGENTS,
  settings: { enabled: true, location: "desk", threads_cap: null },
  lane: { view_width: null, session_width: null }, bots: [], spoken_posts: false, bot_talk: false, thread_bots: 5,
};

/** The thread open at the right, as the core's `read` answers it: its first post is the head, never an item (letter-54547). */
function page(now: number, state: SceneState, opened: DeskThreadRow, cards: DeskJob[]): DeskThreadPage {
  const at = (minutes: number) => now - minutes * MINUTE;
  const first = "테스트는 mention 세션에 이어서 맡겼어요. ";
  const items: DeskItem[] = [
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 2, text: "두 세션을 띄울게요. 버튼 정리는 PR로 낼 일이라 새 worktree에서 해요.", at_ms: at(14), state: "done", thought_ms: null, steps: {} },
    ...cards.map((card, index): DeskItem => ({ kind: "job", id: 3 + index, job_id: card.id })),
    { kind: "user", id: 20, text: "테스트도 같이 돌려 줘", at_ms: at(6), mentions: [] },
    { kind: "reply", mentions: [], missions: [], agent: "claude", id: 21, text: first + "끝나면 여기 알려 드릴게요.", at_ms: at(5), state: "done", thought_ms: null,
      steps: {}, ...(state === "compaction" ? { compactions: [{ at: new TextEncoder().encode(first).length, before: 0, at_ms: at(5) }] } : {}),
    },
    ...(state === "connection" ? [
      { kind: "ask", id: 22, question: "2번 장소에 예약 문의 메일을 보낼까요?", choices: [], session: null, at_ms: at(5), answer: { choice: null, text: "응 보내줘", at_ms: at(4), message: 23, author: HERMES } } as DeskItem,
      { kind: "user", id: 23, text: "응 보내줘", at_ms: at(4), mentions: [], author: HERMES } as DeskItem,
    ] : []),
    // The operator's answer to the mission, where it was given, and the bot's reply after it (mission-149).
    ...(state === "mission-done" ? [
      { kind: "mission_answer", id: 22, mission: "mission-140", question: THREAD_QUESTION, answer: THREAD_ANSWER, option: 1, key: 2, at_ms: at(4) } as DeskItem,
      { kind: "reply", mentions: [], missions: [], agent: "claude", id: 23, text: "미션이 답을 받았어요. 에이전트가 연 파일만 보이게 바꾸는 중이에요.", at_ms: at(3), state: "done", thought_ms: null, steps: {} } as DeskItem,
    ] : []),
    ...(state === "asking" || state === "connection" ? [{ kind: "approval", id: 24, card: "command", command: "npm run build", folder: "~/projects/hide-app/web", reason: null, state: "waiting", options: CLAUDE_OPTIONS, chosen: null, refusal: null } as DeskItem] : []),
  ];
  return {
    row: opened, agent: opened.agent, model: null, effort: null,
    head: { item: 1, text: opened.text, mentions: [], attachments: [], at_unix_ms: opened.at_unix_ms, author: { kind: "operator" } },
    start: { item: answerItem(opened.number), text: "스레드에서 볼게요.", mentions: [], attachments: [], at_unix_ms: opened.at_unix_ms + MINUTE / 2, author: { kind: "bot", id: DEFAULT_BOT, name: "Hide" }, agent: "claude" },
    items: state === "waiting" ? [] : items, more: false,
    queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null,
    spawned: state === "waiting" ? [] : cards.map((card) => ({ job_id: card.id, pane_id: card.pane_id, card })),
    cards: state === "waiting" ? [] : cards, records: [], gone_threads: [],
    profile: null, ...(CONTEXT[state] ? { context: CONTEXT[state] } : {}),
  };
}

/** The projects a thread's sessions went to, as the catalog lists them: each at its own folder. */
const PROJECTS = [{ id: "ws-creator", label: "creator", path: "/Users/me/creator" }, { id: "ws-hide", label: "hide", path: "/Users/me/projects/hide" }];
function projectRow(project: (typeof PROJECTS)[number]) {
  const checkout = { id: `${project.id}:main`, workspace_id: project.id, label: project.label, path: project.path, branch: "main", purpose: null, is_worktree: false, is_primary: true, exists: true, has_panes: false, pull_request: null, tabs: [], active_tab_id: null, strip: [], next_tab_label: "Tab 1" };
  return { id: project.id, label: project.label, path: project.path, device_id: "local", registered: true, temporary: false, checkouts: [checkout] };
}

/**
 * Drawing ⑫'s four cases, each a room of 크리에이터 (or Hide, with no start folder), the projects each thread
 * recorded as the core keeps them, and what the catalog lists: creator at ~/creator, hide-app at ~/projects/hide-app.
 */
const CASE_PROJECTS = [{ id: "ws-creator", label: "creator", path: "/Users/me/creator" }, { id: "ws-hide-app", label: "hide-app", path: "/Users/me/projects/hide-app" }];
const CREATOR = { id: "ws-creator", label: "creator" };
const APP = { id: "ws-hide-app", label: "hide-app" };
/** A project the bot's threads worked in whose folder Hide no longer lists. */
const OLD = { id: "ws-old-site", label: "old-site" };
type ProjectCase = {
  bot: DeskBot; rows: [string, { id: string; label: string }[]][]; listed: typeof CASE_PROJECTS;
  /** 개요's parts in the order the core sends them for these rows (`overview.rs`), `null` for `프로젝트 없음`. */
  parts: ({ id: string; label: string } | null)[];
  /** Sessions, a mission and files the bot's threads started and opened (개요 A). */ work?: boolean;
  /** The bot's seven days as the usage frame carries them; none is a bot whose sessions made no call. */ week?: boolean;
  /** The bot's automations (mission-134). */ automations?: boolean;
  /** 개요's `최근 7일` detail stands at the right. */ weekOpen?: boolean;
  /** The bot's outside connection and a code made for it that waits (PRD external-connections B1, B5). */ connections?: boolean;
  /** Its threads in 내 차례, 읽을 것 and 작업 중 (`NOW_ROWS`). */ now?: boolean;
  /** 파일 in front with what the bot's threads opened, and one file open on the conversation's desk (mission-168). */ files?: boolean;
  /** 볼 것 holds the conversation's page and a thread's page not looked at yet (operator 2026-12-20). */ looks?: boolean;
  /** 파일's list folded to its rail. */ folded?: boolean;
  /** 스레드 in front instead of 파일, which carries the 볼 것 dot. */ dot?: boolean;
};

/**
 * The threads of a bot at work for 개요's top, by place in a case's rows: two that ask (one a question Hide AI read, one a
 * session's approval), one with a finished reply to read, one thinking and one whose session works.
 */
const NOW_ROWS: Partial<DeskThreadRow>[] = [
  { state: "asking", mark: "turn" },
  { state: "asking", mark: "turn" },
  { state: "done", mark: "done", unread: true, replies: 2, preview: { kind: "text", text: "머지 대기열에 올렸어요" }, summary: "PR 머지 대기열에 등록" },
  { state: "thinking", mark: "going", replies: 3, preview: { kind: "text", text: "코어 PR CI를 보고 있어요" }, summary: "코어 PR CI 결과 대기" },
  { state: "working", mark: "waiting", replies: 4, preview: { kind: "text", text: "전후 스크린샷을 찍는 중이에요" }, summary: "전후 스크린샷 대기" },
];
const nowAsks = (rows: readonly DeskThreadRow[], bot: string): DeskThreadAsk[] => [
  { id: `desk:${rows[0]!.number}:3`, thread: rows[0]!.number, bot, title: rows[0]!.title, since_unix_ms: rows[0]!.at_unix_ms, ask: { kind: "question", line: "PRD 초안에 반영할지 확인해 주세요" }, menu: { replies: 0, unread: false, running: 0 } },
  { id: `desk:${rows[1]!.number}:2`, thread: rows[1]!.number, bot, title: rows[1]!.title, since_unix_ms: rows[1]!.at_unix_ms, ask: { kind: "session", name: "release-check", pane_id: "p-release", line: "계정 선택을 직접 하시겠어요?" }, menu: { replies: 0, unread: false, running: 0 } },
];

function creatorBot(project: DeskBot["project"]): DeskBot {
  const selection = { agent: "claude" as const, model: "opus", effort: "high" };
  return { id: "creator", name: "크리에이터", default: false, look: { animal: "frog", color: "sage" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high", selection, project, words: "", memory: true, memory_problem: null, threads: 4, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6 };
}
const HIDE: DeskBot = { ...creatorBot(null), id: "hide", name: "Hide", default: true, look: null, look_picked: false };

function projectCase(state: SceneState): ProjectCase | null {
  switch (state) {
    case "projects-1":
    case "bot-settings":
      return {
        bot: creatorBot({ id: CREATOR.id, name: "creator", gone: false }), listed: CASE_PROJECTS, work: state === "projects-1",
        rows: [["강의 썸네일 시안 세 개 뽑아 줘", [CREATOR]], ["링크드인 글 하나 써보려고…", [CREATOR]], ["Hide 강의 데모 버그 고쳐줘", [CREATOR, APP]], ["기존 인프런 강의 준비 이어서…", [CREATOR]]], parts: [CREATOR, APP],
      };
    case "projects-2":
      return {
        bot: HIDE, listed: CASE_PROJECTS,
        rows: [["이번 주 릴리즈 노트 초안", [APP]], ["어제 회의 메모 정리", []], ["현재 이슈들 몇개 모아서 미션으로…", [APP]], ["링크드인 글 좀 다듬어볼래?", [CREATOR]], ["CI 빨간 거 원인만 봐 줘", [APP]], ["지금 돌고 있는 세션들 뭐뭐있어?", []]], parts: [APP, CREATOR, null],
      };
    case "projects-3":
      return {
        bot: creatorBot({ id: APP.id, name: "hide-app", gone: false }), listed: CASE_PROJECTS,
        rows: [["강의 썸네일 시안 세 개 뽑아 줘", [CREATOR]], ["Hide 강의 데모 버그 고쳐줘", [CREATOR, APP]], ["기존 인프런 강의 준비 이어서…", [CREATOR]], ["새 강의 데모 화면 만들어줘", [APP]]], parts: [APP, CREATOR],
      };
    case "files-tab":
    case "files-looks":
    case "files-folded":
    case "files-dot":
      return {
        ...(state === "files-tab" ? {} : { looks: true as const, folded: state === "files-folded", dot: state === "files-dot" }),
        bot: creatorBot({ id: CREATOR.id, name: "creator", gone: false }), listed: CASE_PROJECTS, files: true,
        rows: [["썸네일 시안 세 개 뽑아 줘", [CREATOR]], ["다음 영상 구성안 잡아 줘", [CREATOR]], ["Hide 강의 데모 버그 고쳐줘", [CREATOR, APP]], ["예고편 30초 만들기", [CREATOR, APP]], ["옛 엔진 로그 봐 줘", [OLD]]], parts: [CREATOR, APP, OLD],
      };
    case "files-none":
      return { bot: HIDE, listed: CASE_PROJECTS, files: true, rows: [["블로그 글 초안 써줘", []], ["이번 주 할 일 정리", []]], parts: [] };
    case "projects-new":
      return { bot: { ...creatorBot({ id: APP.id, name: "hide-app", gone: false }), id: "new", name: "새 봇", look: { animal: "rabbit", color: "lavender" }, threads: 0 }, listed: CASE_PROJECTS, rows: [], parts: [APP] };
    case "projects-none":
      return { bot: HIDE, listed: CASE_PROJECTS, rows: [["블로그 글 초안 써줘", []], ["이번 주 할 일 정리", []]], parts: [null] };
    case "projects-4":
    case "bot-settings-gone":
      return {
        bot: creatorBot({ id: CREATOR.id, name: "creator", gone: true }), listed: CASE_PROJECTS.filter((one) => one.id !== CREATOR.id),
        rows: [["강의 썸네일 시안 세 개 뽑아 줘", [CREATOR]], ["링크드인 글 하나 써보려고…", [CREATOR]], ["Hide 강의 데모 버그 고쳐줘", [CREATOR]], ["기존 인프런 강의 준비 이어서…", [CREATOR]], ["새 글 하나 써줘", []]], parts: [CREATOR, null],
      };
    case "overview-first":
    case "overview-zero":
      return { bot: { ...creatorBot(null), id: "research", name: "리서치", look: { animal: "otter", color: "teal" }, threads: 0 }, listed: state === "overview-zero" ? [] : CASE_PROJECTS, rows: [], parts: [] };
    case "overview-busy":
    case "automations-tab":
    case "overview-week":
    case "overview-connections":
      return {
        bot: creatorBot({ id: CREATOR.id, name: "creator", gone: false }), listed: CASE_PROJECTS, work: true, week: true, automations: true, weekOpen: state === "overview-week", connections: state === "overview-connections" || state === "overview-busy", now: state === "overview-busy",
        rows: [["강의 썸네일 시안 세 개 뽑아 줘", [CREATOR]], ["링크드인 글 하나 써보려고…", [CREATOR]], ["Hide 강의 데모 버그 고쳐줘", [CREATOR, APP]], ["기존 인프런 강의 준비 이어서…", [CREATOR]]], parts: [CREATOR, APP, null],
      };
    case "overview-now":
      return {
        bot: creatorBot({ id: CREATOR.id, name: "creator", gone: false }), listed: CASE_PROJECTS, week: true, automations: true, now: true,
        rows: [["이거 인수인계 받아서 진행해보자", [CREATOR]], ["왜 계속 노란색이지?", [CREATOR]], ["대화 배경색이 헷갈리거든", [APP]], ["hide-ai 봇 스레드 대화분석", [APP]], ["1.4.2 릴리즈 총정리", [APP]]], parts: [CREATOR, APP],
      };
    case "overview-idle":
      return { bot: creatorBot({ id: CREATOR.id, name: "creator", gone: false }), listed: CASE_PROJECTS, rows: [["강의 썸네일 시안 세 개 뽑아 줘", [CREATOR]], ["링크드인 글 하나 써보려고…", [CREATOR]], ["Hide 강의 데모 버그 고쳐줘", [CREATOR, APP]], ["지난달 강의 자료 정리", [CREATOR]], ["수강생 쿠폰 새소식 초안 다듬기", [CREATOR]]], parts: [CREATOR] };
    default:
      return null;
  }
}

/**
 * The busy bot's seven days (mission-134), invented: Claude Code priced, Codex partly unpriced so the total reads `≥`,
 * most of it in creator and some outside every project.
 */
function caseWeek(bot: string, now: number): BotWeek {
  const amounts = [1_200_000, 3_400_000, 0, 2_100_000, 5_600_000, 2_800_000, 3_300_000];
  const days = amounts.map((micro_usd, index) => ({ date: new Date(now - (6 - index) * 24 * 60 * MINUTE).toISOString().slice(0, 10), micro_usd }));
  return {
    bot, micro_usd: 18_400_000, tokens: 2_412_000, days,
    models: [{ agent: "claude", model: "claude-opus-4-1", micro_usd: 14_900_000 }, { agent: "claude", model: "claude-sonnet-4-5", micro_usd: 2_300_000 }, { agent: "codex", model: "gpt-5", micro_usd: 1_200_000 }],
    models_more: 0,
    projects: [{ workspace_id: CREATOR.id, micro_usd: 12_600_000 }, { workspace_id: APP.id, micro_usd: 4_100_000 }, { workspace_id: null, micro_usd: 1_700_000 }],
    projects_more: 0,
    costly: [{ number: 53, title: "Hide 강의 데모 버그 고쳐줘", micro_usd: 7_800_000, unpriced: false }, { number: 51, title: "강의 썸네일 시안 세 개 뽑아 줘", micro_usd: 4_200_000, unpriced: false }, { number: 52, title: "링크드인 글 하나 써보려고…", micro_usd: 2_900_000, unpriced: true }],
    threads: 9, replies: 31, sessions: 14, worked_ms: (6 * 60 + 40) * MINUTE, missions: 2, missions_ended: 1,
    unpriced_agents: ["codex"], partial: true, waiting: false, stale: false, limited: false,
  };
}

/**
 * Where the busy bot's talk from outside came from, as the core lists them (`desk_threads.bots[].outside`; mission-168
 * frame 17): Hide & Peek's conversation and Hermes', each with its newest thread's title (`last_words`).
 */
function caseOutside(now: number): DeskOutsidePlace[] {
  return [
    { place: "hotkey", threads: 1, last_at_unix_ms: now - 12 * MINUTE, last_words: "댓글에 뭐라고 답할지" },
    { place: "connection", id: HERMES.id, name: HERMES.name, threads: 4, last_at_unix_ms: now - 60 * MINUTE, last_words: "이번 주 조회수 보내 줘" },
  ];
}

/** The busy bot's automations: one each morning on weekdays whose last run posted in a thread, one at work now, one paused (mission-134, mission-168 frame 8). */
function caseAutomations(bot: DeskBot, now: number): Automation[] {
  const hour = 60 * MINUTE;
  const run = (number: number, ago: number, state: "succeeded" | "failed", thread: number | null = null) => ({ kind: "run" as const, number, trigger: "scheduled" as const, due_unix_ms: now - ago * hour, started_at_unix_ms: now - ago * hour, ended_at_unix_ms: now - ago * hour + 9 * MINUTE, state, attempt: 1, opened: false, resumable: true, conversation_missing: false, seen: true, ...(thread === null ? {} : { thread: { number: thread, bot: bot.id, state: "done" } }) });
  const base = { agent: { kind: "claude" as const }, folder: { path: "/Users/me/creator", default: false, worktree: false }, running: false, done: false, unseen: 0, bot: { id: bot.id, name: bot.name } };
  return [
    { ...base, id: "a-brief", name: "아침 브리핑", task: "어제 올라온 강의 질문을 모아 정리해 줘.", schedule: { kind: "weekdays", time: "09:00" }, reads_as: { kind: "weekdays", time: "09:00" }, next_run_at_unix_ms: now + 15 * hour, records: [run(3, 9, "succeeded", 53), run(2, 33, "failed"), run(1, 57, "succeeded")] },
    { ...base, id: "a-comments", name: "새 댓글 확인", task: "새 댓글을 주제별로 나눠 줘.", schedule: { kind: "daily", time: "14:00" }, reads_as: { kind: "daily", time: "14:00" }, next_run_at_unix_ms: now + 20 * hour, running: true, records: [run(4, 24, "succeeded")] },
    { ...base, id: "a-weekly", name: "주간 회고 초안", task: "이번 주 스레드를 읽고 회고 초안을 써 줘.", schedule: { kind: "weekly", days: ["fri"], time: "17:00" }, reads_as: { kind: "weekly", days: ["fri"], time: "17:00" }, next_run_at_unix_ms: null, paused: { reason: "operator", at_unix_ms: now - 20 * hour }, records: [] },
  ] as Automation[];
}

/** A project as the core names it on the wire: the catalog's name while the case lists it, else gone under its own. */
function caseProject(shown: ProjectCase, project: { id: string; label: string }): DeskThreadProject {
  const listed = shown.listed.find((one) => one.id === project.id);
  return { id: project.id, label: listed?.label ?? project.label, gone: listed === undefined };
}

/**
 * The room's 개요 parts as the core sends them for the case's threads (`desk_threads.bots[].parts`): the case's parts
 * in its order, each with the threads that worked there (or in none), newest first; a case holds fewer than the
 * core's ten a part.
 */
function caseParts(shown: ProjectCase, drawn: readonly DeskThreadRow[]): DeskBotPart[] {
  const newest = [...drawn].sort((a, b) => b.last_at_unix_ms - a.last_at_unix_ms);
  return shown.parts.map((project) => {
    const went = newest.filter((row) => (project ? (row.projects ?? []).some((one) => one.id === project.id) : (row.projects ?? []).length === 0));
    const recent = went.map((row) => ({ number: row.number, title: row.title, replies: row.replies, last_at_unix_ms: row.last_at_unix_ms }));
    const start = project !== null && project.id === shown.bot.project?.id;
    return { project: project && caseProject(shown, start ? { id: project.id, label: shown.bot.project!.name } : project), start, threads: went.length, recent };
  });
}

/**
 * 개요 A's work: in creator a session that asks and one at work with the files they opened, in hide-app a session at
 * work and the mission a Conductor leads, each started by one of the room's threads.
 */
function caseWork(jobs: Record<string, DeskJob>, now: number, bot: string): { cards: DeskJob[]; files: DeskGlanceFile[] } {
  const at = (project: { id: string; label: string }) => ({ workspace_id: project.id, label: project.label });
  const cards: DeskJob[] = [
    { ...jobs.gallery!, title: "part3 커리큘럼 손보기", question: "3부를 두 장으로 나눌까요?", bot, thread: 51, project: at(CREATOR) },
    { ...jobs.mention!, title: "1-4 덱 html 내보내기", now: "슬라이드 내보내는 중", pull_requests: [], bot, thread: 52, project: at(CREATOR) },
    { ...jobs["1a"]!, title: "Hide 강의 데모 버그 고치기", bot, thread: 53, project: at(APP) },
    { ...jobs.conductor!, bot, thread: 53, project: at(APP), mission: { ...MISSION, id: "mission-131", title: "데모 정리", done: 2, total: 4 } },
  ];
  const file = (id: string, name: string, pane: string, minutes: number): DeskGlanceFile =>
    ({ thread: null, ...OUTPUTS.notes, id, label: name, seen: true, device_id: "local", checkout: "/Users/me/creator", path: `/Users/me/creator/${name}`, pane_id: pane, bot, opened_at_unix_ms: now - minutes * MINUTE });
  const files = [file("deck", "deck-1-4.html", cards[1]!.pane_id!, 4), file("plan", "part3/plan.md", cards[0]!.pane_id!, 15), file("outline", "part3/outline.md", cards[0]!.pane_id!, 22), file("notes", "notes.md", cards[0]!.pane_id!, 40)];
  return { cards, files };
}

/**
 * 파일's case (mission-168, Doop frames 3 and 22): the files the bot's threads opened, the start folder's tree as the
 * core lists it, and 구성안.md open on the conversation's desk under its project.
 */
function caseFiles(drawn: readonly DeskThreadRow[], bot: string, project: boolean, now: number, looks = false) {
  const root = "/Users/me/creator";
  const made = (id: string, name: string, thread: number, minutes: number, kind: DeskOutput["kind"] = "doc"): DeskGlanceFile =>
    ({ ...OUTPUTS.notes, id, kind, label: name.split("/").at(-1)!, seen: true, device_id: "local", checkout: project ? root : null, path: `${project ? root : "/Users/me/.hide/bots/hide"}/${name}`, url: null, pane_id: null, thread, bot, opened_at_unix_ms: now - minutes * MINUTE });
  const files = [made("plan", "기획/구성안.md", drawn[1]!.number, 12), made("thumb", "썸네일-후보.html", drawn[0]!.number, 40, "page")];
  // Two screenshots of one day, whose names differ only at their end.
  // The conversation's own page and a thread's page, neither looked at yet (operator 2026-12-20).
  if (looks) files.push({ ...made("talk-page", "withhide-소개.html", TALK, 3, "page"), seen: false }, { ...made("ad-page", "광고-2차-시안.html", drawn[0]!.number, 8, "page"), seen: false });
  if (project) files.push(made("shot-1", "CleanShot 2026-12-18 at 04.12.png", drawn[2]!.number, 50, "image"), made("shot-2", "CleanShot 2026-12-18 at 06.40.png", drawn[2]!.number, 55, "image"));
  if (!project) return { files, view: null };
  const path = `${root}/기획/구성안.md`;
  const listing = (folder: string, entries: [string, boolean][]) => ({ kind: "file_list", root_path: folder, truncated: false, entries: entries.map(([name, is_directory]) => ({ name, path: `${folder}/${name}`, is_directory })) });
  const listings = {
    [root]: listing(root, [["기획", true], ["댓글", true], ["영상", true], ["썸네일", true], ["README.md", false]]),
    [`${root}/기획`]: listing(`${root}/기획`, [["구성안.md", false], ["자막-규칙.md", false]]),
  };
  const tab = { id: "t-plan", device_id: "local", workspace_id: CREATOR.id, checkout_id: `${CREATOR.id}:main`, path, label: "구성안.md", kind: "file", diff_committed: null, markdown_live: true, wrap: true, dirty: false, preview: false };
  const display = { id: "d-plan", tab_id: tab.id, path, label: "구성안.md", kind: "file", committed: null, preview: false, state: "open", reason: null, origin: { device_id: "local", path: root } };
  const document = { path, language: "markdown", document_kind: "markdown", contents_utf8: PLAN, revision: "sha256:0", dirty: false, readonly_reason: null, conflict: null, save: null };
  const desk = { device_id: "local", path: "hide:desk", thread: TALK, opened: 1, in_front_since: 1, layout: { root: { area: { id: "a1", active: display.id, displays: [display] } }, active_area: "a1", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } } };
  return { files, view: { desk, listings, expanded: Object.keys(listings), editor: { tabs: [tab], active_tab_id: null }, documents: { [tab.id]: document } } };
}

const PLAN = "# 다음 영상 구성안\n\n“자고 일어나면 봇이 뭘 해 놓을 수 있나요?”라는 질문에서 시작해요. 처음 10초는 아침에 받은 결과 화면으로 엽니다.\n\n## 1. 처음 10초\n\n- 알림 온 폰 화면 → 밤새 정리된 댓글 표\n- “이걸 제가 자는 동안 봇이 했어요” 한 줄\n\n## 2. 본론 (6분 안쪽)\n\n| 시간 | 장면 |\n| --- | --- |\n| 0:30 | 자동화 만들기 `매일 14:00` |\n| 2:10 | 결과가 스레드로 쌓이는 모습 |\n| 4:00 | Hermes로 조회수 묻기 |\n";

const OPEN: Partial<Record<SceneState, number>> = { thread: 42, "mission-asks": 42, "mission-net": 42, "mission-merge": 42, "mission-done": 42, running: 42, "context-near": 41, compaction: 42, tabs: 42, asking: 43, connection: 43, waiting: 46, blocked: 45 };

/** Hermes, a bot connection to bot `bot` (PRD external-connections; final3.html), and a code made for the bot that waits for its AI. */
const HERMES = { kind: "connection" as const, id: "conn-hermes", name: "Hermes" };
function caseAccess(bot: string, now: number) {
  return {
    machine: "gallery", limit: 16, pending: [],
    invites: [{ id: "inv-wait", name: "slack-relay", mode: { kind: "bot", bot }, created_ms: now - 2 * MINUTE, expires_ms: now + 8 * MINUTE }],
    connections: [{ id: HERMES.id, name: HERMES.name, mode: { kind: "bot", bot }, program: "/usr/local/bin/hermes", created_ms: now - 20 * 24 * 60 * MINUTE, last_used_ms: now - 3 * MINUTE, post_count: 12, agent_count: 0, mission_count: 0 }],
  };
}

/** How full the open thread's session context is, as its page carries it: Claude Code's 1M window, early and near full; the other states' agents have told none. */
const CONTEXT: Partial<Record<SceneState, DeskContextUsage>> = { thread: { used: 45_210, size: 1_000_000 }, "context-near": { used: 862_400, size: 1_000_000 } };

/** The thread the workspace scene opens: the one the tabs scenes open, its sessions now in a tab of its own. */
const WORKSPACE_THREAD = 42;

/** The thread tab the workspace scene's sessions stand in. */
const THREAD_TAB = "tab-thread-42";

/**
 * The workspace scene's project: its checkout holds the thread's tab, in its bot's group as the core names it, with the
 * panes of the sessions standing there.
 */
function threadTabProject(thread: number, panes: readonly string[]) {
  const project = projectRow(PROJECTS[1]!);
  const [checkout] = project.checkouts;
  const tab = { id: THREAD_TAB, workspace_id: project.id, checkout_id: checkout!.id, label: null, empty: false, delegated: false, panes: panes.map((id) => ({ id })) };
  const agent_groups = { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: [] }, { id: "g-bot", name: "Hide Bot", tabs: [THREAD_TAB], role: "desk", bot: null, threads: [{ thread, tab_id: THREAD_TAB }] }] };
  return { ...project, checkouts: [{ ...checkout!, has_panes: true, tabs: [tab], agent_groups }] };
}

/** The marks the workspace scene's sessions wear: one works, one asks the operator, one rests; the drawing's `●●○`. */
const WORKSPACE_MARKS: Readonly<Record<string, DeskJob["mark"]>> = { mention: "going", gallery: "turn", release: "quiet" };

/** A thread's pull request, as a session's row lists it. */
function pull(number: number, state: SessionPull["state"], title: string): SessionPull {
  return { url: `https://github.com/with-hide/hide/pull/${number}`, number, title, state, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null };
}

/**
 * What the core publishes for the thread's sessions beside their cards: the Conductor's row with its pull request and
 * its two workers under it, the mention session's row with its own, and the mission the Conductor leads, so the session
 * tab and the replies tab draw them with the pane head's own parts.
 */
/** What thread 42's agent still runs in the background, the core's list on its row from its record (mission-135 running-tray-bot). */
function runningWork(now: number): Pick<DeskThreadRow, "subagents" | "subagent_rows" | "background" | "background_rows"> {
  return {
    subagents: 1,
    background: 1,
    subagent_rows: [{ id: "bg:a1", kind: "Explore", task: "mention 버튼이 쓰이는 곳 모두 찾기", started_unix_ms: now - 2 * MINUTE }],
    background_rows: [{ id: "bg:b1", task: "pnpm --dir web test --watch", started_unix_ms: now - 5 * MINUTE }],
  };
}

/**
 * The session thread 42 started, still working, as the sidebar holds its row (the one the tray draws, as a session's
 * conversation draws its children): its agent, when its turn began and its line, as running-tray's gallery child has.
 */
function runningSession(now: number, cards: DeskJob[]): AgentRow {
  const mention = cards.find((card) => card.id === "mention")!;
  const row = agent({ pane_id: mention.pane_id!, group: "working", mark: "going", status_code: "working", elapsed: "6m", state: galleryAgentState("a1", null, now - 6 * MINUTE), identity_label: mention.title, agent_kind: mention.agent_kind ?? "claude" });
  return {
    ...row,
    state: { ...row.state, line: { text: "명령 실행 중", mode: "quiet" }, mark_tone: { kind: "working", read: false }, chip_tone: { kind: "working", read: false } },
    last_prompt_at_unix_ms: now - 6 * MINUTE,
    turn: { phase: "working", started_at_unix_ms: now - 6 * MINUTE, left: { background: 0, children: 0, subagents: 0 } },
  } as AgentRow;
}

/**
 * What the core puts on an open thread's row as its sessions' made (`hide-core/src/runtime/desk/made.rs`), for the scene's invented
 * cards, a gallery stand-in for the core it has not: each mission once, each View once, and each pull request of their rows once
 * with the pane whose list holds it.
 */
function sceneMade(cards: readonly DeskJob[], rows: readonly AgentRow[], files: readonly DeskGlanceFile[]): DeskThreadMade {
  const outputs: NonNullable<DeskThreadMade["outputs"]> = [];
  const add = (output: DeskOutput, project: string | null) => {
    if (!outputs.some((one) => one.id === output.id)) outputs.push({ ...output, project });
  };
  // The core's made holds Views alone; a card's pull request outputs are its row's PR list, gathered below.
  for (const card of cards) for (const output of card.outputs) if (output.kind !== "pr") add(output, card.project.workspace_id);
  for (const file of files) add(file, null);
  const missions = [...new Set(cards.flatMap((card) => (card.mission ? [card.mission.id] : [])))];
  const pulls = rows.flatMap((row) => (row.pulls?.pulls ?? []).map((pull) => ({ ...pull, pane: row.pane_id })))
    .filter((pull, at, all) => all.findIndex((one) => one.url === pull.url) === at);
  return { outputs, missions, pulls };
}

function sessionRows(now: number, cards: DeskJob[]): { agents: AgentRow[]; mission: Mission } {
  // A working row's state, borrowed from the gallery's fixed wire values (`agentStates.json`), which name no Desk pane.
  const state = galleryAgentState("a1", null, now - 3 * MINUTE);
  const sessionRow = (card: DeskJob, extra: Partial<AgentRow>) => agent({ pane_id: card.pane_id!, group: "working", mark: "going", status_code: "working", elapsed: "3m", state, identity_label: card.title, agent_kind: card.agent_kind, ...extra });
  const conductor = cards.find((card) => card.id === "conductor")!;
  const workers = cards.filter((card) => card.id === "1a" || card.id === "1b");
  const mention = cards.find((card) => card.id === "mention")!;
  const mission = { ...missionFixture("running", now).mission, id: conductor.mission!.id, title: conductor.mission!.title, device_id: "local" };
  mission.conductor = { ...mission.conductor, pane_id: conductor.pane_id!, session: null, present: true };
  return {
    mission,
    agents: [
      sessionRow(conductor, { pulls: { pulls: [pull(3520, "mergeable", "봇 스레드 위쪽을 패인 머리 한 줄로")] }, lineage_child_pane_ids: workers.map((one) => one.pane_id!), direct_child_counts: { working: 1, done: 1, error: 0, approval: 0, question: 0 } } as Partial<AgentRow>),
      ...workers.map((one) => sessionRow(one, { lineage_parent_pane_id: conductor.pane_id, mark: one.activity === "done" ? "quiet" : "going" } as Partial<AgentRow>)),
      sessionRow(mention, { pulls: { pulls: [pull(1903, "pending", "mention 버튼 정리")] } } as Partial<AgentRow>),
    ],
  };
}

/** The mission's question and the operator's answer the thread's conversation keeps in the `mission-done` state. */
const THREAD_QUESTION = "에이전트가 프로젝트 바깥에서 연 파일을 Hide 안에서 어디까지 보여 줄까요? 같은 폴더의 다른 파일까지 열어 두면 편하지만, 운영자가 보지 않은 파일이 화면에 나올 수 있어요.";
const THREAD_ANSWER = "에이전트가 연 파일만 보여 주고, 같은 폴더의 다른 파일은 운영자가 직접 열 때까지 감춰 둬요";

/** The mission a thread's session conducts in the `mission-*` states: asking a decision, or done with one pull request still open. */
function threadMissionScene(state: SceneState, now: number): Mission | null {
  if (state !== "mission-asks" && state !== "mission-done" && state !== "mission-merge" && state !== "mission-net") return null;
  const base = missionFixture("running", now).mission;
  const mission: Mission = { ...base, id: "mission-140", title: "바깥 파일 보기 범위 정리", device_id: "local", conductor: { ...base.conductor, pane_id: "hide:thread:42", session: null, thread: { thread: 42 }, present: true, takes_answers: true } };
  if (state === "mission-net") {
    const node = mission.nodes.find((one) => one.key === "screen") ?? mission.nodes[0]!;
    const since = now - 43 * MINUTE;
    return {
      ...mission, decision: null, question: null,
      safety_net: { conductor_present: true, since_unix_ms: since, nodes: [{ key: node.key, title: node.title, reason: "warning_stopped", pr: null, since_unix_ms: since, choices: ["resume", "drop"] }], choices: ["hand_back"], parent_told: { agent_id: "agent-thread-86", name: "#86", thread: 86, told_at_unix_ms: now - 23 * MINUTE } },
      asks: [{ kind: "safety_net", since_unix_ms: since }],
    };
  }
  if (state === "mission-asks") {
    return {
      ...mission, decision: THREAD_QUESTION, answer: null, answer_failed: null,
      question: { key: 2, why: null, options: [THREAD_ANSWER, "같은 폴더의 파일까지 함께 보여 줘요"], recommend: 1, node: null, asked_at_unix_ms: now - 20_000 },
      asks: [{ kind: "decision", since_unix_ms: now - 20_000 }],
      // What the question shows to look at (`--show`): a file not looked at yet and a page that closed since.
      decision_views: [
        { device_id: "local", checkout_path: mission.checkout_path, display_id: "v-notes", view: "t-notes", kind: "file", label: "보기-범위-메모.md", by: "conductor", unseen: true },
        { device_id: "local", checkout_path: mission.checkout_path, display_id: "v-screens", view: "t-screens", kind: "browser", label: "화면 시안", by: "conductor", closed: true },
      ],
    };
  }
  const nodes = mission.nodes.map((node, index) => ({ ...node, status: "done" as const, ...(index === 0 ? { pr: 1503, pr_state: "mergeable" as const, prs: [{ number: 1503, state: "mergeable" as const, url: null, repo: "", reference: null }] } : {}) }));
  if (state === "mission-merge") return { ...mission, status: "merge_wait", nodes, landing_order: [nodes[0]!.key], decision: null, question: null, asks: [], answer: null };
  // Delivered, the mission forgot the answer; the thread's conversation keeps it (`THREAD_ANSWER`).
  return { ...mission, status: "done", nodes, decision: null, question: null, asks: [], closed_at_unix_ms: now - 60_000, answer: null };
}

/** The row `스레드 지우기…` asks about, with what deleting it ends and leaves (`DeskThreadEnding`, issue 3784). */
function deleteScene(state: string, now: number): DeskThreadRow {
  const base = row(43, now, "결제 로그 정리하고 재현 테스트도 붙여 줘", { replies: 4 });
  const mine = (id: number, title: string, mark: "going" | "quiet", working: boolean) => ({ pane_id: `w1:p${id}`, title, mark, project: "shop-api", working });
  if (state === "delete-sessions") {
    return { ...base, ending: { sessions: [mine(2, "결제 로그 정리", "going", true), mine(3, "재현 테스트 추가", "quiet", false)] } };
  }
  return base;
}

/**
 * The room of `child-work` (operator decision 2026-12-10): one post per case of the lines under a reply bar, each with
 * what the core sends of its missions and sessions (`child_work`), the missions in the store as the core holds them,
 * the one that asks named in its row's `asking_missions`.
 */
function childWorkCase(now: number): { rows: DeskThreadRow[]; missions: Mission[] } {
  const child = (pane: string, title: string, agent: string, extra: Partial<DeskThreadChildSession> = {}): DeskThreadChildSession => ({ job: `job-${pane}`, pane_id: `w1:${pane}`, title, agent_kind: agent, mark: extra.ask ? "turn" : "going", started_at_unix_ms: now - 5 * MINUTE, ...extra });
  const base = missionFixture("running", now).mission;
  const running: Mission = { ...base, id: "mission-150", title: "봇 답글줄 진행 표시" };
  const asking: Mission = { ...base, id: "mission-151", title: "봇 아이콘 시안", decision: "시안 고르기", question: null };
  asking.asks = fixtureAsks(asking);
  const merging: Mission = { ...base, id: "mission-152", title: "스레드 목록 정리", status: "merge_wait", nodes: base.nodes.map((node) => ({ ...node, status: "done" as const })) };
  const post = (number: number, text: string, extra: Partial<DeskThreadRow>) => row(number, now, text, { replies: 3, last_reply_at_unix_ms: now - 4 * MINUTE, ...extra });
  // What the thread's sessions made, as the core gathers their pull requests and their descendants' on its row.
  const made = (...pulls: SessionPull[]) => ({ made: { pulls: pulls.map((one) => ({ ...one, pane: "w1:p1" })) } });
  return {
    missions: [running, asking, merging],
    rows: [
      post(61, "세션 셋에 나눠서 화면 고쳐 줘", { state: "working", mark: "waiting", ...made(pull(3878, "pending", "답글줄 둘째 줄")), child_work: { sessions: [child("p1", "화면 구현", "claude"), child("p2", "지표 확인", "codex"), child("p3", "문서 정리", "grok")] } }),
      post(62, "답글줄 진행 표시 미션으로 해 줘", { state: "working", mark: "waiting", child_work: { missions: [running.id] } }),
      post(63, "미션 돌리고 지표도 따로 봐 줘", { state: "working", mark: "waiting", ...made(pull(3880, "pending", "지표 화면"), pull(3881, "pending", "지표 API")), child_work: { missions: [running.id], sessions: [child("p4", "지표 확인", "codex"), child("p5", "로그 읽기", "claude")] } }),
      post(64, "설정 화면 고치고 테스트까지", { state: "asking", mark: "turn", child_work: { sessions: [child("p6", "설정 화면 구현", "claude", { ask: "approval" }), child("p7", "테스트 보강", "codex")] } }),
      post(65, "봇 아이콘 시안 세 개 뽑아 줘", { state: "asking", mark: "turn", asking_missions: [asking.id], missions: [asking.id], child_work: { missions: [asking.id] } }),
      post(66, "스레드 목록 정리 미션", { replies: 4, ...made(pull(3871, "mergeable", "스레드 목록 정리")), child_work: { missions: [merging.id] } }),
      post(67, "세션 결과 읽고 다음 할 일 정해 줘", { state: "thinking", mark: "going", ...made(pull(3884, "pending", "다음 할 일")), child_work: { sessions: [child("p8", "화면 구현", "claude"), child("p9", "리뷰", "codex")] } }),
      post(69, "릴리스 노트 마무리", { replies: 4, unread: true, mark: "done", ...made(pull(3866, "merged", "릴리스 노트")), preview: { kind: "text", text: "릴리스 노트 PR 머지 완료" }, summary: "릴리스 노트 PR 머지 완료" }),
    ],
  };
}

export function HideBotScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = (params.get("state") ?? "list") as SceneState;
  if (!HIDE_BOT_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown Hide Bot scene ${state}`);
  const now = useMemo(() => Date.now(), []);
  const actions = useMemo(() => createActions(() => true), []);
  const jobs = useMemo(() => storyJobs(now), [now]);
  const deleting = state.startsWith("delete-") ? deleteScene(state, now) : null;
  const list = useMemo(() => {
    const drawn = rows(now);
    if (state !== "blocked") return drawn;
    return drawn.map((one) => (one.number === 45 ? { ...one, state: "stopped" as const, mark: "quiet" as const, blocked: "signed_out" as const } : one));
  }, [now, state]);
  const asks: DeskThreadAsk[] = useMemo(() => [
    { id: "desk:43:22", thread: 43, bot: "hide", title: "갤러리 캡처 라이트·다크로 비교해 줘", since_unix_ms: now - 4 * MINUTE, menu: { replies: 0, unread: false, running: 0 }, ask: { kind: "approval", card: "command" } },
    { id: "desk:44:9", thread: 44, bot: "hide", title: "어제 머지된 PR 요약해 줘", since_unix_ms: now - 12 * MINUTE, menu: { replies: 0, unread: false, running: 0 }, ask: { kind: "question", line: "주간 노트에도 옮겨 둘까요?" } },
  ], [now]);

  useLayoutEffect(() => {
    if (deleting) {
      document.documentElement.classList.toggle("dark", theme === "dark");
      document.documentElement.classList.toggle("light", theme === "light");
      return undefined;
    }
    if (state === "child-work") {
      const shown = childWorkCase(now);
      answerReads(shown.rows, DEFAULT_BOT, null, null);
      useShellStore.setState({
        connection: "live", agents: [], desk: DESK, deskThreads: section(shown.rows), deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } }, deskLive: null,
        rest: { ui_state: { interface_language: "ko", agent_logo_mode: "shown" }, navigator: { siblings_shown: 3, devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac", agent_scope: { raised: [], desk_asks: [] } }], workspaces: [] }, missions: { items: shown.missions } },
        access: { machine: "gallery", limit: 16, pending: [], invites: [], connections: [] },
        pairing: NOTHING_UNDER_WAY,
      } as never);
      useUiStore.setState({ screen: { kind: "desk" }, overviewOpen: false, deskRoom: DESK_ROOM_CLOSED } as never);
      document.documentElement.classList.toggle("dark", theme === "dark");
      document.documentElement.classList.toggle("light", theme === "light");
      return () => void configureDeskThreadCalls(null);
    }
    const shown = projectCase(state);
    if (shown) {
      const drawn = shown.rows.map(([text, projects], index) => row(51 + index, now, text, { bot: shown.bot.id, replies: 1 + ((index * 3) % 7), summary: null, projects: projects.map((project) => caseProject(shown, project)), ...(shown.now ? NOW_ROWS[index] : {}) }));
      const asked = shown.now ? nowAsks(drawn, shown.bot.id) : [];
      answerReads(drawn, shown.bot.id, null, null);
      const bots = shown.bot.id === "hide" ? [HIDE] : [HIDE, shown.bot];
      const work = shown.work ? caseWork(jobs, now, shown.bot.id) : { cards: [], files: [] };
      const weeks = shown.week ? [caseWeek(shown.bot.id, now)] : [];
      const filed = shown.files ? caseFiles(drawn, shown.bot.id, shown.parts.length > 0, now, shown.looks === true) : null;
      useShellStore.setState({
        connection: "live", agents: [],
        desk: { ...DESK, bots, lane: shown.folded ? { ...DESK.lane, list_folded: true } : DESK.lane },
        deskThreads: section(drawn, asked, shown.bot.id, caseParts(shown, drawn), shown.now ? caseOutside(now) : []), deskJobs: { jobs: work.cards, workers: [], named: [], records: [], moved: [], glance: { sessions: work.cards.map((card) => card.pane_id!), files: [...work.files, ...(filed?.files ?? [])] } }, deskLive: null,
        rest: { ui_state: { interface_language: "ko", ...(filed?.view ? { expanded_paths: filed.view.expanded } : {}) }, navigator: { siblings_shown: 3, devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac", agent_scope: { raised: [], desk_asks: [] } }], workspaces: shown.listed.map(projectRow) }, ...(filed?.view ? { desk_view: filed.view.desk } : {}) },
        ...(filed?.view ? { listings: filed.view.listings, editor: filed.view.editor, documents: filed.view.documents } : {}),
        access: shown.connections ? caseAccess(shown.bot.id, now) : { machine: "gallery", limit: 16, pending: [], invites: [], connections: [] },
        pairing: NOTHING_UNDER_WAY,
        usage: { nodes: [{ bots: weeks, projects_failed: false, agents: [] }] },
        automations: { items: shown.automations ? caseAutomations(shown.bot, now) : [] },
      } as never);
      const front = openBot(DESK_ROOM_CLOSED, shown.bot.id);
      const tab = state === "automations-tab" ? selectTab(front, "automations") : shown.dot ? selectTab(front, "threads") : state === "overview-first" || state === "overview-zero" || shown.files ? selectTab(front, "files") : front;
      useUiStore.setState({ screen: { kind: "desk" }, overviewOpen: false, deskRoom: state.startsWith("bot-settings") ? openSettings(front, { id: shown.bot.id }) : shown.weekOpen ? openPage(front, "week") : tab } as never);
      document.documentElement.classList.toggle("dark", theme === "dark");
      document.documentElement.classList.toggle("light", theme === "light");
      return () => void configureDeskThreadCalls(null);
    }
    const thread = state === "workspace" ? WORKSPACE_THREAD : (OPEN[state] ?? null);
    const many = state === "tabs";
    const tabbed = state === "workspace";
    const extra = many ? ["conductor", "gallery", "release", "record", "1b"] : tabbed ? ["gallery", "release"] : [];
    const cards = [jobs.mention!, jobs["1a"]!, ...extra.map((id) => jobs[id]!)].map((card) => ({ ...card, thread, ...(tabbed && card.id in WORKSPACE_MARKS ? { mark: WORKSPACE_MARKS[card.id]! } : {}), ...(card.id === "conductor" ? { outputs: [OUTPUTS.notes, OUTPUTS.light3], mission: { ...MISSION, id: "mission-124" } } : {}) }));
    const sessions = many ? sessionRows(now, cards) : null;
    const connected = state === "connection";
    const shownList = connected ? list.map((one) => {
      if (one.number === thread) return { ...one, opener: HERMES };
      if (one.number === 42) return { ...one, opener: { kind: "operator" as const, from: "Muse" } };
      return one;
    })
      : state === "running" ? list.map((one) => (one.number === thread ? { ...one, ...runningWork(now) } : one)) : list;
    const opened = shownList.find((one) => one.number === thread);
    answerReads(list, DEFAULT_BOT, opened ? () => page(now, state, opened, cards) : null, thread);
    // The thread worked in two projects, so its replies tab's 파일 asks which (Doop 12-04 ⑨, 3).
    const files = state === "needs-you" ? [READ_FILE] : [];
    // Each row carries what its own sessions and bot made, as the core puts it there.
    const madeOf = (number: number) => {
      const own = cards.filter((card) => card.thread === number);
      const panes = new Set(own.map((card) => card.pane_id));
      return sceneMade(own, (sessions?.agents ?? []).filter((row) => panes.has(row.pane_id)), files.filter((file) => file.thread === number));
    };
    // The thread's mission (with-hide/hide issue 3802), named on its row as the core records it.
    const asked = threadMissionScene(state, now);
    const withMade = (many ? list.map((row) => (row.number === thread ? { ...row, projects: PROJECTS.map(({ id, label }) => ({ id, label, gone: false })) } : row)) : shownList)
      .map((row) => (asked && row.number === thread
        ? { ...row, made: { ...madeOf(row.number), missions: [asked.id] }, missions: [asked.id], asking_missions: asked.asks?.length ? [asked.id] : [] }
        : { ...row, made: madeOf(row.number) }));
    const deskThreads = section(withMade, asks);
    const scope = { ...EMPTY_GALLERY_SCOPE, raised: [], desk_asks: asks.map((ask) => ask.thread) };
    useShellStore.setState({
      connection: "live", desk: DESK, deskThreads, deskJobs: { jobs: cards, workers: [], named: [], records: [], moved: [], glance: { sessions: [], files } }, deskLive: null,
      agents: sessions?.agents ?? (state === "running" ? [runningSession(now, cards)] : []),
      ...(state === "needs-you" ? { automations: { items: LINE_AUTOMATIONS(now), unseen: 0 } } : {}),
      // The running tray's rows draw their agents' logos, as the operator's sidebar does with logos shown.
      rest: { ui_state: { interface_language: "ko", ...(state === "running" ? { agent_logo_mode: "shown" } : {}) }, navigator: { siblings_shown: 3, devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac", agent_scope: scope }], workspaces: many ? PROJECTS.map(projectRow) : tabbed ? [threadTabProject(thread!, cards.filter((card) => card.id in WORKSPACE_MARKS).map((card) => card.pane_id!))] : [] }, ...(sessions ? { missions: { items: [sessions.mission] } } : asked ? { missions: { items: [asked] } } : state === "needs-you" ? { missions: { items: [workMission(now)] } } : {}) },
      access: connected ? caseAccess("hide", now) : { machine: "gallery", limit: 16, pending: [], invites: [], connections: [] },
      pairing: NOTHING_UNDER_WAY,
    } as never);
    const room = thread === null ? DESK_ROOM_CLOSED : openThread(DESK_ROOM_CLOSED, thread);
    useUiStore.setState({ screen: { kind: "desk" }, overviewOpen: false, deskRoom: room, deskBoxes: state === "room-quote" ? { [botBox(DEFAULT_BOT)]: { ...EMPTY_BOX, quote: ROOM_QUOTE(now) } } : {} } as never);
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    return () => void configureDeskThreadCalls(null);
  }, [state, theme, now, list, asks, jobs, deleting]);

  if (deleting) {
    return (
      <TooltipProvider>
        <div className="h-screen bg-background text-foreground" data-hide-bot-scene={state}>
          <ThreadDeleteDialog row={deleting} busy={false} failed={null} onConfirm={noop} onClose={noop} />
        </div>
      </TooltipProvider>
    );
  }

  const body = state === "needs-you" ? (
    <aside className="flex h-full w-(--size-sidebar-ideal) flex-col border-r border-sidebar-border bg-sidebar" data-hide-bot-scene-sidebar="true">
      <SidebarTopLine searchChord={null} onSearch={noop} />
      <SidebarBots tiles={SCENE_TILES} selected={null} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      <ul className="py-xs">
        {[...asks].sort((a, b) => a.since_unix_ms - b.since_unix_ms).map((ask) => <SidebarDeskAskRow key={ask.thread} ask={{ ...ask, device_id: "local" }} inset="var(--spacing-md)" actions={actions} />)}
        {/* A line the operator read, resting in 쉬는 중: its turn mark dimmed and its line grey. */}
        {asks[0] ? <SidebarDeskAskRow key="rest" ask={{ ...asks[0], thread: -1, device_id: "local" }} rest inset="var(--spacing-md)" actions={actions} /> : null}
        {/* A finished reply no window has read, its line to read with the View its bot opened (mission-132 bot-reads). */}
        <SidebarDeskThreadRow line={{ thread: READ_THREAD, row: readRow(now), since_unix_ms: now - 12 * MINUTE, device_id: "local" }} inset="var(--spacing-md)" actions={actions} />
        {/* Threads at work, each its one row of 작업 중 (operator 2026-12-11): its agent thinking, and only its session working; its bot's face marked while an automation keeps it. */}
        {WORK_ROWS(now).map((work) => <SidebarDeskThreadRow key={work.number} line={{ thread: work.number, row: work, since_unix_ms: work.last_at_unix_ms, device_id: "local" }} work inset="var(--spacing-md)" actions={actions} />)}
      </ul>
    </aside>
  ) : state === "settings" ? (
    <div className="w-(--size-settings-sheet-w) max-w-full p-xl"><BotsTab actions={actions} /></div>
  ) : <DeskScreen actions={actions} />;
  return (
    <TooltipProvider>
      <div className="flex h-screen min-h-0 bg-background text-foreground" data-hide-bot-scene={state}>{body}</div>
    </TooltipProvider>
  );
}
