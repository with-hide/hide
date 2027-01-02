// A bot's lasting conversation in its room, from the store: one afternoon's talk with one bot, drawn at each moment a
// screen differs, its messages, the threads started from them and the boxes written in. Its pages are answered here as
// the core answers `desk_thread_call`; nothing leaves the page.

import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { DeskScreen } from "../DeskScreen";
import { TooltipProvider } from "../components/ui/tooltip";
import { botBox, startBox, threadBox, type DeskBox, EMPTY_BOX } from "../deskBoxes";
import type { DeskItem, DeskJob } from "../desk";
import { configureDeskThreadCalls, receiveDeskThreadResult, type DeskThreadCall } from "../deskThreadCall";
import { DESK_ROOM_CLOSED, type DeskRoomWindow, enterBox, openBot, openOutside, openStart, openThread, selectTab } from "../deskRoom";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { NOTHING_UNDER_WAY } from "../pairing";
import type { Automation, DeskBot, DeskBotPart, DeskContextUsage, DeskGlanceFile, DeskLiveTurn, DeskOutsidePlace, DeskSection, DeskThreadAsk, DeskThreadChildSession, DeskThreadPage, DeskThreadRow, DeskThreadsSection, DeskTurnLine, Mission } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { AGENTS, OUTPUTS, storyJobs } from "./deskSceneData";
import { missionFixture } from "./MissionScene";

export const HIDE_BOT_TALK_SCENES = [
  { state: "talk", label: "The lasting conversation: each message, the threads started from it as lines under it (a question, work, a finished reply to read, a mission at work), its box and 개요" },
  { state: "opened", label: "The bot opened two threads while the operator writes: their lines slide in and light once, the words and the cursor stay" },
  { state: "thread", label: "A thread open at the right with its question: its line stands on the selection, the conversation's box stands dimmed with the words written there" },
  { state: "both", label: "The conversation's box with the cursor beside a thread at work, whose box stands whole and dimmed, keeps its own words and stops its turn" },
  { state: "waits", label: "A message waiting behind a thread's turn, and the session the thread started" },
  { state: "idle", label: "The conversation with no thread open; a message under the pointer offers 답하기 first" },
  { state: "start", label: "새 스레드 from a message, not sent yet: the quote, its box, and the dashed line under the message" },
  { state: "sent", label: "The new thread sent: named by Hide AI, its replies, and its line resting" },
  { state: "blocked", label: "A thread whose agent signed out: its box says why and offers Settings, the conversation's box takes the cursor; a stopped line offers 다시 시도, a waiting one 취소" },
  { state: "lines", label: "Every state a thread's line has: thinking, its work running, asking, a question read, a reply to read, resting, waiting, stopped, its bot and its work both at work, a question read over its work, not sent" },
  { state: "many", label: "Seven threads from one message: the finished ones fold into 지난 스레드 n개 더 보기, and unfold with 접기" },
  { state: "mine", label: "My messages as bubbles at the right: a thread's line right under my bubble with no title, box or branch (Doop 23 A), the bot answering twice under one head, a long message of mine folded to six lines with 더 보기, and a long answer of the bot's whole" },
  { state: "records", label: "A tool call and a letter as one folded line inside the bot's own reply, on both sides" },
  { state: "first", label: "A bot never talked to: its face, one line and four first tasks; 개요 keeps what it can start, 외부 대화, the automations and the start folder" },
  { state: "returned", label: "개요 with one thread at work, named by its mission's step, and 바깥에서 온 대화 with how many each place holds" },
  { state: "threads-tab", label: "스레드 tab (T1, frame 11): 스레드 찾기, 거르기, 진행 중 and 끝남, the outside rows saying where they came from" },
  { state: "outside", label: "모두 n › from 개요: the 스레드 tab kept on 외부 대화, the hotkey's talk and Hermes's four" },
  { state: "outside-codes", label: "개요's 바깥에서 온 대화 with no talk yet: a code that waits and one that ran out over 다른 곳과 연결하기" },
] as const;

type SceneState = (typeof HIDE_BOT_TALK_SCENES)[number]["state"];

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** The conversation's number: past every ordinary thread's, as the core numbers it. */
const TALK = 4_503_599_627_370_498;
const BOT = "marketing";
const PROJECT = { id: "ws-video", label: "video-studio", path: "/Users/me/projects/video-studio" };

const checkout = { id: `${PROJECT.id}:main`, workspace_id: PROJECT.id, label: PROJECT.label, path: PROJECT.path, branch: "main", purpose: null, is_worktree: false, is_primary: true, exists: true, has_panes: false, pull_request: null, tabs: [], active_tab_id: null, strip: [], next_tab_label: "Tab 1" };

const MARKETING: DeskBot = {
  id: BOT, name: "마케팅", default: false, look: { animal: "fox", color: "slate" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
  selection: { agent: "claude", model: "opus", effort: "high" }, project: { id: PROJECT.id, name: PROJECT.label, gone: false }, words: "", memory: true, memory_problem: null, threads: 42, running: 2, profile: null, role: null, answer_style: "", talk_limit: 6,
};
const DESK: DeskSection = {
  selection: { agent: "claude", model: "opus", effort: "high" }, agents: AGENTS, settings: { enabled: true, location: "desk", threads_cap: null }, lane: { view_width: null, session_width: null }, bots: [MARKETING], spoken_posts: false, bot_talk: false, thread_bots: 5,
};

/** The moment a scene is drawn at, on the afternoon's own clock. */
const DRAWN_AT: Record<SceneState, string> = { talk: "10:08", opened: "10:01", thread: "10:08", both: "10:10", waits: "10:12", idle: "10:14", start: "10:15", sent: "10:19", blocked: "09:18", lines: "10:20", many: "10:20", mine: "15:52", records: "10:35", first: "10:00", returned: "10:42", "threads-tab": "14:04", outside: "10:42", "outside-codes": "10:42" };

/** `HH:MM` of the afternoon the scene draws, as a time before `now`; `days` before it for another day. */
type Clock = (time: string, days?: number) => number;
function clockOf(state: SceneState, now: number): Clock {
  const minutes = (time: string) => Number(time.slice(0, 2)) * 60 + Number(time.slice(3));
  return (time, days = 0) => now - (minutes(DRAWN_AT[state]) - minutes(time)) * MINUTE - days * DAY;
}

const me = (id: number, at_ms: number, text: string): DeskItem => ({ kind: "user", id, text, at_ms, mentions: [] });
const bot = (id: number, at_ms: number, text: string, lines: DeskTurnLine[] = []): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...(lines.length > 0 ? { lines } : {}) });
const handed = (id: number, to: { thread?: number; name: string; line: string; body?: string; read?: boolean }): DeskItem => ({ kind: "handed", id, agent_id: `agent-${id}`, pane_id: "", project: null, letter_kind: "request", letter_id: `letter-${id}`, agent_kind: "claude", mark: null, read: true, ...to });
const letter = (id: number, at_ms: number, from: { thread?: number; name: string; line: string; body?: string }): DeskItem => ({ kind: "letter", id, agent_id: `agent-${id}`, pane_id: "", letter_kind: "reply", letter_id: `letter-${id}`, at_ms, agent_kind: "claude", mark: null, ...from });
const item = (at: number, id: number): DeskTurnLine => ({ kind: "item", at, id });
const ran = (id: string, title: string, kind: "execute" | "read", output = ""): DeskTurnLine => ({ kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: id, title, kind, status: "completed", ...(output ? { content: [{ type: "content", content: { type: "text", text: output } }] } : {}) } as Extract<DeskTurnLine, { kind: "tool" }>["call"] });

/** One thread's row, started from message `item` of the conversation. */
function row(number: number, title: string, at: number, start: { item: number; by?: "bot" | "operator" | "automation" } | null, extra: Partial<DeskThreadRow> = {}): DeskThreadRow {
  return {
    number, bot: BOT, opener: { kind: "operator" }, ...(start ? { origin: { conversation: TALK, item: start.item, opened_by: start.by ?? "bot", asked_in: "conversation" } } : {}),
    at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: at, agent: "claude", title, text: title, text_cut: false, files: 0, attachments: [], preview: { kind: "text", text: extra.summary ?? title }, summary: null,
    replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [{ id: PROJECT.id, label: PROJECT.label, gone: false }], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at, ...extra,
  };
}

const live = (started_at_ms: number): DeskLiveTurn => ({ text: "", started_at_ms, step: "other", lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 0 });

/** The mission thread 131 leads: five steps, `done` of them done and `step` at work. */
const TRAILER = "mission-131";
function trailer(now: number, done: number, step: string): Mission {
  const base = missionFixture("running", now).mission;
  const nodes = ["장면 고르기", "컷 붙이기", "자막 넣기", "소리 맞추기", "내보내기"].map((title, index) => ({
    ...base.nodes[0]!, key: `n${index}`, title: index === done ? step : title, depends_on: [], status: index < done ? ("done" as const) : index === done ? ("working" as const) : ("waiting" as const), children: [],
  }));
  return { ...base, id: TRAILER, title: "30초 예고편", nodes, done, total: 5, decision: null, question: null, asks: [] } as Mission;
}

const ASK = "실제 사례와 기능 소개 중 어느 쪽으로 시작할까요?";
const askOf = (since: number): DeskThreadAsk => ({ id: "desk:130:3", thread: 130, bot: BOT, title: "첫 장면 정하기", since_unix_ms: since, ask: { kind: "bot", line: ASK }, menu: { replies: 0, unread: false, running: 0 } });

type Side = { items: DeskItem[]; opened: "bot" | "operator"; start: number; words: { at: number; text: string }; queued?: DeskThreadPage["queued"]; context?: DeskContextUsage; question?: DeskThreadAsk; agent?: DeskThreadRow["agent"] };
type Drawn = {
  /** The conversation's messages, its first one its head. */
  talk: DeskItem[]; rows: DeskThreadRow[]; asks: DeskThreadAsk[]; resting?: DeskThreadAsk[]; live: Record<string, DeskLiveTurn>; missions: Mission[];
  sides: Record<number, Side>;
  /** The room and its boxes as the moment has them. */
  room: DeskRoomWindow; boxes: Record<string, DeskBox>;
  /** Threads that come after the room was drawn, as the bot opens them. */
  later?: { rows: DeskThreadRow[]; asks: DeskThreadAsk[]; live: Record<string, DeskLiveTurn> };
  agents?: DeskSection["agents"];
};

const written = (text: string, extra: Partial<DeskBox> = {}): DeskBox => ({ ...EMPTY_BOX, draft: { text, mentions: [] }, ...extra });
const ROOM = openBot(DESK_ROOM_CLOSED, BOT);

function drawn(state: SceneState, now: number): Drawn {
  const at = clockOf(state, now);
  if (state === "first" || state === "outside-codes") return { talk: [], rows: [], asks: [], live: {}, missions: [], sides: {}, room: state === "first" ? ROOM : openOutside(ROOM), boxes: {} };
  if (state === "blocked") return blockedMorning(at, now);
  if (state === "lines" || state === "many") return everyLine(state, at, now);
  const yesterday: DeskItem[] = [
    me(1, at("15:02", 1), "이번 주 영상은 목요일 공개 맞지?"),
    bot(2, at("15:02", 1), "네, 목요일 저녁 7시예요. 썸네일만 정해지면 바로 올릴 수 있어요."),
    me(3, at("16:48", 1), "이번 달 영상 네 편 조회수 추이 좀 알려 줘."),
    bot(4, at("16:49", 1), "네 편 평균 1.8만이에요. 세 번째 편만 3.2만으로 높았고, 제목에 “퇴근”이 들어간 편이에요."),
    me(5, at("17:20", 1), "지난 영상 썸네일 문구가 좀 약하지 않아?"),
    bot(6, at("17:21", 1), "결과가 안 보여서 약해요. “3일 만에”처럼 숫자를 넣으면 나아질 거예요."),
  ];
  const opening = [me(7, at("10:00"), "다음 영상은 봇 자동화로 가자. 지난 영상 반응 보고 구성 좀 잡아 줘."), bot(8, at("10:01"), "영상 시작을 어떻게 할지 같이 정하면 좋겠어요. 그동안 지난 영상 댓글을 살펴볼게요.")];
  const thumbnails = row(127, "썸네일 문구 후보", at("17:30", 1), { item: 6, by: "operator" }, { unread: true, mark: "done", replies: 3, summary: "세 가지로 좁혔어요. 두 번째를 추천해요" });
  const asking = (since: number) => row(130, "첫 장면 정하기", at("10:01") - 1_000, { item: 8 }, { state: "asking", mark: "turn", last_at_unix_ms: since });
  const chosen = (closed: number) => row(130, "첫 장면 정하기", at("10:01") - 1_000, { item: 8 }, { last_at_unix_ms: closed, last_reply_at_unix_ms: closed, replies: 2, summary: "실제 사례로 시작, 알림 온 폰 화면이 먼저" });
  const working = (line: string) => row(129, "지난 영상 댓글 분석", at("10:01"), { item: 8 }, { state: "thinking", mark: "going", working_line: line, sessions: 2, last_at_unix_ms: at("10:06") });
  const trailerRow = row(131, "예고편 만들기", at("10:04"), { item: 12 }, { state: "working", mark: "waiting", sessions: 1, running: 1, missions: [TRAILER], child_work: { missions: [TRAILER] } });
  const talked: DeskItem[] = [
    ...yesterday, ...opening,
    me(9, at("10:02"), "사람들이 제일 궁금해하는 게 뭐야?"),
    bot(10, at("10:02"), "아직 보는 중인데, “자고 일어나면 봇이 뭘 해 놓을 수 있나요?”라는 질문이 자주 보여요."),
    me(11, at("10:04"), "오 좋다. 예고편도 하나 만들어 줘."),
    bot(12, at("10:04"), "30초짜리로 만들게요."),
  ];
  const told: DeskItem[] = [
    ...talked,
    me(13, at("10:08"), "댓글 분석은 자동화 처음 쓰는 사람 질문만 따로 봐 달라고 해 줘."),
    handed(14, { thread: 129, name: "지난 영상 댓글 분석", line: "자동화를 처음 쓰는 사람 질문만 따로 봐 주세요." }),
    bot(15, at("10:08"), "전했어요. 나누던 건 그대로 두고 한 묶음 더 만들 거예요.", [item(0, 14)]),
  ];
  const question: Side = {
    start: 8, opened: "bot", words: { at: at("10:01"), text: "다음 영상의 처음 10초를 같이 정한다." }, context: { used: 60_000, size: 1_000_000 }, question: askOf(at("10:05")),
    items: [
      bot(2, at("10:01"), "처음 10초를 두 가지로 생각해 봤어요. “자는 동안 뭘 해 주나요?”라는 댓글이 많아서, 저는 아침에 받은 결과부터 보여 주는 쪽을 추천해요."),
      { kind: "ask", id: 3, question: "처음 10초를 어떻게 시작할까요?", choices: ["실제 사례로 시작", "기능 소개로 시작"], session: null, at_ms: at("10:05"), answer: null },
    ],
  };
  const sorted: DeskItem[] = [
    bot(2, at("10:05"), "질문이 담긴 댓글은 86개예요. 이렇게 나뉘어요.\n\n- 밤에 맡길 수 있는 일 32\n- 설정 방법 25\n- 요금과 사용량 17\n- 기타 12", [ran("c1", "댓글 214개", "read")]),
    { kind: "user", id: 3, text: "자동화를 처음 쓰는 사람 질문만 따로 봐 주세요.", at_ms: at("10:08"), mentions: [], author: { kind: "bot", id: BOT, name: "마케팅" } },
  ];
  const comments: Side = { start: 8, opened: "bot", words: { at: at("10:01"), text: "지난 영상 댓글을 주제별로 나눈다." }, context: { used: 110_000, size: 1_000_000 }, items: sorted };
  switch (state) {
    case "opened":
      return {
        talk: [...yesterday, ...opening], rows: [thumbnails], asks: [], live: {}, missions: [], sides: {}, room: enterBox(ROOM, "centre"), boxes: { [botBox(BOT)]: written("사람들이 제일 궁금해하는 게") },
        later: { rows: [asking(now), working("댓글 불러오는 중")], asks: [askOf(now)], live: { 129: live(now - 3_000) } },
      };
    case "talk":
    case "thread": {
      const at130 = at("10:05");
      return {
        talk: talked, rows: [thumbnails, asking(at130), working("댓글 86개를 주제별로 나누는 중"), trailerRow], asks: [askOf(at130)], live: { 129: live(at("10:06")) }, missions: [trailer(now, 2, "자막 넣는 중")], sides: { 130: question },
        room: state === "talk" ? ROOM : openThread(ROOM, 130), boxes: state === "talk" ? {} : { [botBox(BOT)]: written("그리고 영상 길이는 8분 안쪽으로"), [threadBox(130)]: written("실제 사례로 가자. 근데 보고서보다 알림 온 폰 화면이 먼저면 좋겠어.") },
      };
    }
    case "both":
      return {
        talk: told, rows: [thumbnails, chosen(at("10:09")), working("처음 쓰는 사람 질문 고르는 중"), trailerRow], asks: [], live: { 129: live(now - 8_000) }, missions: [trailer(now, 3, "소리 맞추는 중")], sides: { 129: comments },
        room: enterBox(openThread(ROOM, 129), "centre"), boxes: { [botBox(BOT)]: written("그리고 영상 길이는 8분 안쪽으로 하자"), [threadBox(129)]: written("댓글 원문도 표로 같이") },
      };
    case "waits": {
      const table = job(now);
      return {
        talk: [...told, me(16, at("10:09"), "그리고 영상 길이는 8분 안쪽으로 하자"), bot(17, at("10:09"), "네, 8분 안쪽으로 잡을게요. 구성안 쓸 때 반영할게요.")],
        rows: [thumbnails, chosen(at("10:09")), { ...working("원문 다시 읽는 중"), child_work: undefined }, trailerRow], asks: [], live: { 129: live(now - 41_000) }, missions: [trailer(now, 3, "소리 맞추는 중")],
        sides: { 129: {
          ...comments,
          items: [...sorted, bot(4, at("10:09"), "처음 쓰는 사람 질문은 21개예요. “어디서부터 시작해요?”가 제일 많아요."), me(5, at("10:10"), "원문도 같이 보고 싶어. 표로 정리해 줘."), { kind: "job", id: 6, job_id: table.id }, bot(7, at("10:10"), "원문까지 붙이려면 양이 많아서 하나 더 띄워 나눠 볼게요.", [item(new TextEncoder().encode("원문까지 붙이려면 양이 많아서 하나 더 띄워 나눠 볼게요.").length, 6)])],
          queued: [{ id: 8, text: "“설정 방법” 묶음은 빼도 돼.", at_ms: now - 10_000, mentions: [], deliverable: true }],
        } },
        room: openThread(ROOM, 129), boxes: {},
      };
    }
    case "idle":
      return { talk: told, rows: [thumbnails, chosen(at("10:09")), working("원문을 표로 옮기는 중"), trailerRow], asks: [], live: { 129: live(at("10:13")) }, missions: [trailer(now, 3, "소리 맞추는 중")], sides: {}, room: ROOM, boxes: {} };
    case "start":
      return {
        talk: told, rows: [thumbnails, chosen(at("10:09")), working("원문을 표로 옮기는 중"), trailerRow], asks: [], live: { 129: live(at("10:13")) }, missions: [trailer(now, 3, "소리 맞추는 중")], sides: {},
        room: openStart(ROOM, { conversation: TALK, item: 10 }), boxes: { [startBox({ conversation: TALK, item: 10 })]: written("이 질문으로 영상 제목 세 개만 뽑아 줘. 평소 말투로.") },
      };
    case "sent":
      return {
        talk: told, rows: [thumbnails, chosen(at("10:09")), working("표 확인하는 중"), trailerRow, row(132, "영상 제목 정하기", at("10:14"), { item: 10, by: "operator" }, { last_at_unix_ms: now, last_reply_at_unix_ms: now, replies: 2, summary: "‘자는 동안 봇한테 일을 맡겨 봤어요’로 정함" })], asks: [], live: { 129: live(at("10:13")) }, missions: [trailer(now, 3, "소리 맞추는 중")],
        sides: { 132: {
          start: 10, opened: "operator", words: { at: at("10:14"), text: "이 질문으로 영상 제목 세 개만 뽑아 줘. 평소 말투로." }, context: { used: 50_000, size: 1_000_000 },
          items: [bot(2, at("10:14"), "세 개 뽑았어요. 두 번째가 댓글에 나온 말이랑 제일 비슷해요.\n\n1. 봇한테 맡기고 퇴근했습니다\n2. 자는 동안 봇한테 일을 맡겨 봤어요\n3. 아침에 열어 본 봇의 업무 일지"), me(3, at("10:15"), "2번으로 가자. 구성안에도 넣어 줘."), bot(4, at("10:15"), "네, 2번으로 정하고 구성안 맨 위에 넣어 둘게요.")],
        } },
        room: openThread(ROOM, 132), boxes: {},
      };
    case "mine":
      return mineTalk(at);
    case "records":
      return records(at, now);
    case "returned":
    case "outside": {
      const rest = (number: number, title: string, time: string, summary: string) => row(number, title, at("10:01"), { item: 8 }, { last_at_unix_ms: at(time), last_reply_at_unix_ms: at(time), summary });
      return {
        talk: [...told, me(16, at("10:09"), "그리고 영상 길이는 8분 안쪽으로 하자"), bot(17, at("10:09"), "네, 8분 안쪽으로 잡을게요. 구성안 쓸 때 반영할게요.")],
        rows: [{ ...thumbnails, unread: false, mark: "quiet", summary: "두 번째 문구로 정함" }, rest(130, "첫 장면 정하기", "10:09", "실제 사례로 시작, 알림 온 폰 화면이 먼저"), rest(129, "지난 영상 댓글 분석", "10:38", "처음 쓰는 사람 질문 21개까지 표로 정리"), trailerRow],
        asks: [], live: {}, missions: [trailer(now, 4, "화질 확인하는 중")], sides: {}, room: state === "outside" ? openOutside(ROOM) : ROOM, boxes: {},
      };
    }
    case "threads-tab":
      return { talk: told, rows: everyThread(at), asks: [{ ...askOf(at("14:02")), id: "desk:131:4", thread: 131, title: "예고편 만들기", ask: { kind: "bot", line: "배경 음악을 A와 B 중에 골라 주세요" } }], live: {}, missions: [], sides: {}, room: selectTab(ROOM, "threads"), boxes: {} };
  }
}

/** Doop 16 and 18: my words at the right, a thread hanging from one of them, two answers in a row, my long plan folded and the bot's long answer whole. */
function mineTalk(at: Clock): Drawn {
  const plan = [
    "다음 영상 구성 정리해 줘. 아래가 지금까지 정한 거야.",
    "1. 처음 10초는 알림 온 폰 화면으로 시작한다. 보고서 화면은 그다음.",
    "2. 본론은 6분 안쪽. 자동화 하나 만드는 걸 처음부터 끝까지 보여 준다.",
    "3. 자동화는 매일 14:00 새 댓글 확인. 결과가 스레드로 쌓이는 장면 꼭 넣기.",
    "4. 중간에 Hermes에서 조회수 물어보는 장면 30초.",
    "5. 마지막은 구독 부탁 대신 다음 영상 예고로 끝낸다.",
    "6. 자막은 짧게, 한 줄에 14자 넘지 않게.",
    "7. 배경 음악은 지난 영상 것 그대로.",
  ].join("\n");
  const outline = [
    "구성안을 다시 썼어요.",
    "",
    "1. 0:00 알림 온 폰 화면, “자는 동안 봇이 한 일”",
    "2. 0:10 보고서 화면으로 넘어가기",
    "3. 0:40 자동화 만들기: 매일 14:00 새 댓글 확인",
    "4. 3:30 스레드로 쌓이는 결과 보여 주기",
    "5. 4:30 Hermes에서 조회수 물어보기",
    "6. 5:40 다음 영상 예고",
    "",
    "자막은 한 줄 14자 안쪽으로 맞춰 둘게요.",
  ].join("\n");
  const talk: DeskItem[] = [
    me(1, at("15:38"), "다음 영상은 봇 자동화로 가자. 지난 영상 반응 보고 구성 좀 잡아 줘."),
    bot(2, at("15:39"), "좋아요. 지난 영상 댓글부터 볼게요."),
    me(3, at("15:40"), "썸네일도 같이 바꾸고 싶어. 후보 몇 개 만들어 줄래?"),
    me(4, at("15:42"), "오 좋다. 예고편도 하나 만들어 줘."),
    bot(5, at("15:42"), "30초짜리로 만들게요."),
    bot(6, at("15:43"), "15초짜리 세로 버전도 하나 더 만들어 둘게요."),
    me(7, at("15:48"), plan),
    bot(8, at("15:50"), outline),
  ];
  const thumbnails = row(127, "썸네일 문구 후보", at("15:40"), { item: 3, by: "operator" }, { unread: true, mark: "done", replies: 3, summary: "세 가지로 좁혔어요. 두 번째를 추천해요" });
  return { talk, rows: [thumbnails], asks: [], live: {}, missions: [], sides: {}, room: ROOM, boxes: {} };
}

/** Forty-four threads over three weeks, four of them in no project: today's, yesterday's and back. */
function everyThread(at: Clock): DeskThreadRow[] {
  const one = (number: number, title: string, time: string, days: number, summary: string | null, extra: Partial<DeskThreadRow> = {}) => row(number, title, at(time, days), { item: 8 }, { summary, preview: summary === null ? null : { kind: "text", text: summary }, ...extra });
  const older = ["썸네일 글꼴 바꾸기", "지난달 조회수 정리", "커뮤니티 글 초안", "협찬 메일 답장", "배경 음악 저작권 확인", "대본 맞춤법 보기"];
  return [
    one(133, "새 댓글 확인 · 12-15", "14:00", 0, "답할 만한 댓글 3개를 골라 뒀어요", { unread: true, mark: "done", opener: { kind: "automation", id: "a-comments", name: "새 댓글 확인", day: "12-15" } }),
    one(131, "예고편 만들기", "13:50", 0, "배경 음악 후보 두 개", { state: "asking", mark: "turn" }),
    one(129, "지난 영상 댓글 분석", "11:38", 0, "처음 쓰는 사람 질문 21개까지 표로 정리"),
    one(132, "영상 제목 정하기", "10:19", 0, "‘자는 동안 봇한테 일을 맡겨 봤어요’로 정함"),
    one(130, "첫 장면 정하기", "10:09", 0, "실제 사례로 시작, 알림 온 폰 화면이 먼저"),
    one(128, "새 댓글 확인 · 12-14", "14:00", 1, "새로 답할 댓글 없음", { opener: { kind: "automation", id: "a-comments", name: "새 댓글 확인", day: "12-14" } }),
    one(127, "썸네일 문구 후보", "13:30", 1, "두 번째 문구로 정함"),
    one(126, "12월 영상 일정 짜기", "16:00", 3, "네 편, 매주 목요일 공개"),
    one(125, "경쟁 채널 구독자 변화", "15:00", 3, null, { state: "stopped" }),
    one(124, "채널 소개 글 다듬기", "11:00", 3, "짧은 버전으로 바꿈"),
    ...Array.from({ length: 34 }, (_, index) => one(123 - index, older[index % older.length]!, "11:00", 5 + Math.floor(index / 3), "정리해서 올렸어요", index % 9 === 4 ? { projects: [] } : {})),
  ];
}

/** What came from outside: one talk by the hotkey, and four threads of a connection, with a code that waits and one that ran out. */
const HERMES = { id: "conn-hermes", name: "Hermes" };
function outsideTalk(at: Clock): { source: DeskThreadRow; threads: DeskThreadRow[] } {
  const one = (number: number, title: string, time: string, days: number, summary: string): DeskThreadRow => ({ ...row(number, title, at(time, days), null, { summary }), source: "connection", opener: { kind: "connection", ...HERMES } });
  return {
    source: { ...row(88, "댓글에 뭐라고 답할지", at("10:30"), null, { summary: "짧게 고맙다고 하고 다음 영상 얘기로 이으면 좋아요" }), source: "hotkey" },
    threads: [one(141, "이번 주 조회수 보내 줘", "09:40", 0, "목요일에 올린 영상이 2.1만이에요"), one(140, "다음 공개일 확인", "10:10", 1, "목요일 저녁 7시예요"), one(139, "채널 소개 글 보내 줘", "10:10", 3, "짧은 버전으로 보냈어요"), one(138, "지난달 영상 목록", "10:10", 5, "다섯 편을 표로 정리했어요")],
  };
}
function accessOf(state: SceneState, now: number) {
  const mode = { kind: "bot", bot: BOT };
  const code = (id: string, name: string, left: number) => ({ id, name, mode, created_ms: now - 10 * MINUTE + left, expires_ms: now + left });
  return {
    machine: "gallery", limit: 16, pending: [],
    invites: state === "outside-codes" ? [code("inv-wait", "slack-relay", 8 * MINUTE), code("inv-past", "nightly", -MINUTE)] : [],
    connections: state === "returned" || state === "outside" ? [{ ...HERMES, mode, program: null, created_ms: now - 20 * DAY, last_used_ms: now - 62 * MINUTE, post_count: 4, agent_count: 0, mission_count: 0 }] : [],
  };
}

/** The session thread 129 started to put the comments in a table. */
function job(now: number): DeskJob {
  return { ...storyJobs(now).mention!, id: "job-table", pane_id: "w1:table", bot: BOT, thread: 129, title: "댓글 원문 표로 정리", outputs: [], pull_requests: [], project: { workspace_id: PROJECT.id, label: PROJECT.label } };
}

/** What a tool did and what a letter said, each one line inside the bot's reply, in the conversation and in the thread. */
function records(at: Clock, now: number): Drawn {
  const body = "자동화를 처음 쓰는 사람 질문만 따로 봐 주세요. 지금까지 나눈 묶음은 그대로 두고 하나 더 만들어 주세요.";
  const done = "다 했어요. 처음 쓰는 사람 질문은 21개예요";
  const table = { ...job(now), state: "ended" as const };
  const moved = "원문은 양이 많아서 하나 더 띄워 나눠 볼게요.";
  const answer = "처음 쓰는 사람 질문은 21개예요. 표에 원문까지 붙였어요.";
  return {
    talk: [
      me(1, at("10:08"), "댓글 분석은 자동화 처음 쓰는 사람 질문만 따로 봐 달라고 해 줘."),
      handed(2, { thread: 129, name: "지난 영상 댓글 분석", line: body, body }),
      { ...(bot(3, at("10:08"), "전했어요. 나누던 건 그대로 두고 한 묶음 더 만들 거예요.", [{ kind: "thought", at: 0, text: "" }, ran("t1", "스레드 목록 보기", "execute"), ran("t2", `스레드 #${129} 읽기`, "execute"), item(0, 2)]) as Extract<DeskItem, { kind: "reply" }>), thought_ms: 4_000 },
      letter(4, at("10:34"), { thread: 129, name: "지난 영상 댓글 분석", line: done, body: `${done}. “어디서부터 시작해요?”가 제일 많아요.` }),
      bot(5, at("10:34"), "댓글 분석이 끝났어요. 처음 쓰는 사람은 “어디서부터 시작해요?”를 제일 많이 물었어요.", [item(0, 4), ran("t3", "댓글-분류.md", "read")]),
    ],
    rows: [row(129, "지난 영상 댓글 분석", at("10:01"), null, { sessions: 2, last_at_unix_ms: at("10:33"), summary: done })], asks: [], live: {}, missions: [],
    sides: { 129: {
      start: 1, opened: "bot", words: { at: at("10:01"), text: "지난 영상 댓글을 주제별로 나눈다." },
      items: [
        { kind: "user", id: 2, text: body, at_ms: at("10:08"), mentions: [], author: { kind: "bot", id: BOT, name: "마케팅" } },
        { kind: "job", id: 3, job_id: table.id },
        bot(4, at("10:09"), moved, [...Array.from({ length: 6 }, (_, index) => ran(`s${index}`, `표 ${index + 1}`, "execute" as const)), item(0, 3)]),
        letter(5, at("10:33"), { name: table.title, line: "86개를 표로 옮겼어요" }),
        { kind: "session_end", id: 6, agent_id: "agent-5", pane_id: table.pane_id!, name: table.title, end: "done", turn: at("10:10"), at_ms: at("10:33") },
        handed(7, { thread: TALK, name: "마케팅", line: done, body: done }),
        bot(8, at("10:33"), answer, [item(0, 5), item(0, 6), item(new TextEncoder().encode(answer).length, 7)]),
      ],
    } },
    room: openThread(ROOM, 129), boxes: {},
  };
}

/** A morning where one thread's agent signed out, one stopped and one waits for a seat. */
function blockedMorning(at: Clock, now: number): Drawn {
  const stopped = row(135, "경쟁 채널 구독자 변화", at("09:11"), { item: 2 }, { agent: "codex", state: "stopped", mark: "turn", blocked: "signed_out", last_at_unix_ms: at("09:12"), last_reply_at_unix_ms: at("09:12") });
  return {
    talk: [
      me(1, at("09:10"), "경쟁 채널 세 곳 구독자 변화 보고, 다음 편 대본 초안도 써 줘. 배경 음악이랑 자막 글꼴 후보도."),
      bot(2, at("09:11"), "네 가지로 나눠서 할게요. 대본 초안이 제일 급해 보여서 먼저 시작했어요."),
      me(3, at("09:15"), "구독자 변화는 왜 멈췄어?"),
      bot(4, at("09:15"), "그 일은 Codex로 하고 있었는데 로그인이 풀렸어요. 설정에서 다시 로그인하면 멈춘 데서 이어서 할게요. 급하면 새로 Claude Code로 시작할 수도 있어요."),
      me(5, at("09:16"), "로그인할게. 잠깐만."),
    ],
    rows: [
      stopped,
      row(136, "다음 편 대본 초안", at("09:11"), { item: 2 }, { state: "thinking", mark: "going", working_line: "구성안 읽는 중" }),
      row(137, "배경 음악 후보", at("09:11"), { item: 2 }, { state: "stopped", mark: "unread", last_at_unix_ms: at("09:15"), last_reply_at_unix_ms: at("09:15"), unread: true }),
      row(138, "자막 글꼴 후보", at("09:11"), { item: 2 }, { state: "waiting", mark: "waiting", wait: 2, waiting_since_unix_ms: at("09:11"), replies: 0 }),
    ],
    asks: [{ id: "desk:135:3", thread: 135, bot: BOT, title: stopped.title, since_unix_ms: at("09:12"), ask: { kind: "question", line: "Codex 로그인이 풀려 멈췄어요" }, menu: { replies: 0, unread: false, running: 0 } }],
    live: { 136: live(now - 2 * MINUTE) }, missions: [],
    sides: { 135: {
      start: 2, opened: "bot", agent: "codex", words: { at: at("09:11"), text: "경쟁 채널 세 곳의 구독자 변화를 본다." },
      items: [
        { ...(bot(2, at("09:12"), "첫 번째 채널은 지난달보다 구독자가 1,200명 늘었어요. 나머지 두 곳을 볼게요.", [ran("c1", "채널 1곳", "read")]) as Extract<DeskItem, { kind: "reply" }>), agent: "codex", state: "stopped" },
        { kind: "notice", id: 3, notice: "login_needed", agent: "codex", detail: "codex login" },
      ],
    } },
    room: openThread(ROOM, 135), boxes: {}, agents: AGENTS.map((agent) => (agent.id === "codex" ? { ...agent, signed_in: false } : agent)),
  };
}

/** Every state of a line, each under a message of its own; or seven threads from one message. */
function everyLine(state: "lines" | "many", at: Clock, now: number): Drawn {
  const child = (pane: string, title: string, agent: string): DeskThreadChildSession => ({ job: `job-${pane}`, pane_id: `w1:${pane}`, title, agent_kind: agent, mark: "going", started_at_unix_ms: now - 5 * MINUTE });
  const start = (index: number) => ({ item: state === "many" ? 2 : 2 + index * 2 });
  const read = (thread: number): DeskThreadAsk => ({ ...askOf(at("09:20")), id: `desk:${thread}:3`, thread });
  const rows = [
    row(129, "지난 영상 댓글 분석", at("10:01"), start(0), { state: "thinking", mark: "going", working_line: "댓글 86개를 주제별로 나누는 중" }),
    row(131, "예고편 만들기", at("10:02"), start(1), { state: "working", mark: "waiting", last_at_unix_ms: at("10:16"), missions: [TRAILER], child_work: { missions: [TRAILER], sessions: [child("p1", "자막 글꼴 찾기", "codex")] } }),
    row(130, "첫 장면 정하기", at("10:03"), start(2), { state: "asking", mark: "turn" }),
    row(133, "첫 장면 정하기", at("09:04"), start(3), { state: "asking", mark: "turn", mark_read: true }),
    row(127, "썸네일 문구 후보", at("17:30", 1), start(4), { unread: true, mark: "done", summary: "세 가지로 좁혔어요. 두 번째를 추천해요" }),
    row(132, "영상 제목 정하기", now, start(5), { summary: "‘자는 동안 봇한테 일을 맡겨 봤어요’로 정함" }),
    row(138, "자막 글꼴 후보", at("10:10"), start(6), { state: "waiting", mark: "waiting", wait: 2, waiting_since_unix_ms: at("10:10"), replies: 0 }),
    row(137, "배경 음악 후보", at("10:17"), start(7), { state: "stopped", mark: "quiet" }),
    row(141, "지난 영상 자막 고치기", at("10:18"), start(8), { state: "thinking", mark: "going", working_line: "명령 실행 중", child_work: { sessions: [child("p2", "자막 오탈자 찾기", "claude")] } }),
    row(142, "예고편 다시 자르기", at("10:19"), start(9), { state: "thinking", mark: "going", working_line: "명령 실행 중", child_work: { missions: [TRAILER], sessions: [child("p3", "컷 후보 고르기", "codex"), child("p4", "음악 맞추기", "claude")] } }),
    row(143, "협찬 문의 정리", at("10:20"), start(10), { state: "asking", mark: "turn", mark_read: true, child_work: { sessions: [child("p5", "지난 문의 모으기", "codex")] } }),
  ];
  const labels = ["생각 중, 일하는 중", "맡긴 일이 도는 중", "내 차례", "읽어 둔 질문", "읽을 것", "지난 스레드", "대기", "멈춤", "봇도 세션도 일하는 중", "봇과 미션과 세션이 일하는 중", "읽어 둔 질문과 도는 세션", "아직 안 보낸 새 스레드"];
  const past = ["커뮤니티 글 초안", "지난달 조회수 정리", "협찬 메일 답장"].map((title, index) => row(120 + index, title, at("09:30"), { item: 2 }, { summary: "정리해서 올렸어요" }));
  return {
    talk: state === "many" ? [me(1, at("10:00"), "이번 주에 할 일을 나눠서 맡아 줘."), bot(2, at("10:01"), "일곱 가지로 나눠서 시작할게요.")] : labels.flatMap((label, index) => [me(1 + index * 2, at("10:00"), label), bot(2 + index * 2, at("10:01"), "맡아 둘게요.")]),
    rows: state === "many" ? [...past, rows[0]!, rows[2]!, rows[5]!, rows[4]!] : rows, asks: [askOf(at("10:17"))], resting: state === "many" ? [] : [read(133), read(143)], live: { 129: live(now - 2 * MINUTE) }, missions: [trailer(now, 2, "자막 넣는 중")], sides: {},
    room: ROOM, boxes: state === "many" ? {} : { [startBox({ conversation: TALK, item: 24 })]: written("이 질문으로 영상 제목 세 개만 뽑아 줘") },
  };
}

/** The section the core sends for the rows: each in the one group it belongs to, and the bot's conversation beside them. */
function section(rows: readonly DeskThreadRow[], asks: DeskThreadAsk[], resting: DeskThreadAsk[], talk: readonly DeskItem[], at: number, outside: ReturnType<typeof outsideTalk> | null = null, counted: { listed: number; video: number } | null = null): DeskThreadsSection {
  const list = [...rows, ...(outside?.threads ?? [])].sort((a, b) => a.at_unix_ms - b.at_unix_ms || a.number - b.number);
  const asking = asks.map((ask) => ask.thread);
  const reads = list.filter((one) => !asking.includes(one.number) && one.unread).map((one) => one.number);
  const active = list.filter((one) => ["thinking", "waiting", "working"].includes(one.state) && !asking.includes(one.number) && !reads.includes(one.number)).map((one) => one.number);
  const counts = { asking: asking.length, reads: reads.length, active: active.length };
  const conversation = talk.length === 0 ? null : { ...row(TALK, MARKETING.name, at, null), source: "conversation" as const, projects: [] };
  const recent = [...list].reverse().slice(0, 10).map((one) => ({ number: one.number, title: one.title, replies: one.replies, last_at_unix_ms: one.last_at_unix_ms }));
  const listed = counted?.listed ?? rows.length;
  const video = counted?.video ?? rows.filter((one) => (one.projects ?? []).length > 0).length;
  // Every thread the 스레드 tab lists counts in a project part, the talk from outside (in no project here) too.
  const every = listed + (outside ? outside.threads.length + 1 : 0);
  const parts: DeskBotPart[] = listed === 0 ? [] : [{ project: { id: PROJECT.id, label: PROJECT.label, gone: false }, start: true, threads: video, recent }, ...(every > video ? [{ project: null, start: false, threads: every - video, recent: [] }] : [])];
  const automated = rows.filter((one) => one.opener.kind === "automation").length;
  const opened = { room: listed - automated, automation: automated, outside: outside ? outside.threads.length + 1 : 0 };
  const came: DeskOutsidePlace[] = outside ? [{ place: "hotkey", threads: 1, last_at_unix_ms: outside.source.last_at_unix_ms }, { place: "connection", ...HERMES, threads: outside.threads.length, last_at_unix_ms: outside.threads[0]!.last_at_unix_ms }] : [];
  return {
    sources: [], ...(outside ? { sources: [outside.source] } : {}),
    rows: list, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts, asking, active, reads, unread: reads.length > 0, asks, resting, unreadable: false,
    bots: [{ bot: BOT, rows_rev: 1, conversation, unread: reads.length > 0, turn: asking.length > 0, counts, more: false, parts, listed, opened, outside: came, desk: TALK, outside_unread: false }],
  };
}

/** The conversation's page, or a thread's, as the core's `read` answers it. */
function pageOf(shown: Drawn, number: number, cards: DeskJob[], section: DeskThreadsSection): DeskThreadPage | null {
  const frame = { model: "opus", effort: "high", more: false, queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: cards.map((card) => ({ job_id: card.id, pane_id: card.pane_id, card })), cards, records: [], gone_threads: [] };
  if (number === TALK) {
    const conversation = section.bots?.[0]?.conversation;
    const [head, ...items] = shown.talk;
    if (!conversation || head?.kind !== "user") return null;
    return { profile: null, ...frame, row: conversation, agent: "claude", head: { item: head.id, text: head.text, mentions: [], attachments: [], at_unix_ms: head.at_ms, author: { kind: "operator" } }, items };
  }
  const side = shown.sides[number];
  const own = section.rows.find((one) => one.number === number);
  const from = side && shown.talk.find((one) => one.id === side.start);
  if (!side || !own || !from || (from.kind !== "reply" && from.kind !== "user")) return null;
  const author = { kind: "bot" as const, id: BOT, name: MARKETING.name };
  return {
    ...frame, row: own, agent: side.agent ?? "claude", items: side.items, queued: side.queued ?? [],
    head: { item: 1, text: side.words.text, mentions: [], attachments: [], at_unix_ms: side.words.at, author: { kind: "operator" }, ...(side.opened === "bot" ? { author } : {}) },
    start: { item: from.id, text: from.text, mentions: [], attachments: [], at_unix_ms: from.at_ms, author: from.kind === "reply" ? author : { kind: "operator" }, agent: from.kind === "reply" ? from.agent : null },
    ...(side.context ? { context: side.context } : {}), profile: null, ...(side.question ? { question: side.question, question_folds: true } : {}),
  };
}

function automations(now: number): Automation[] {
  const base = { agent: { kind: "claude" as const }, folder: { path: PROJECT.path, default: false, worktree: false }, running: false, done: false, unseen: 0, bot: { id: BOT, name: MARKETING.name }, records: [] };
  const next = (hour: number, days: number) => new Date(now + days * DAY).setHours(hour, 0, 0, 0);
  return [
    { ...base, id: "a-comments", name: "새 댓글 확인", task: "새 댓글을 보고 답이 필요한 것만 알려 줘.", schedule: { kind: "daily", time: "14:00" }, reads_as: { kind: "daily", time: "14:00" }, next_run_at_unix_ms: next(14, 0) },
    { ...base, id: "a-weekly", name: "주간 콘텐츠 정리", task: "지난주 콘텐츠를 정리해 줘.", schedule: { kind: "weekly", days: ["mon"], time: "09:00" }, reads_as: { kind: "weekly", days: ["mon"], time: "09:00" }, next_run_at_unix_ms: next(9, 6) },
  ] as Automation[];
}

function files(state: SceneState, at: Clock): DeskGlanceFile[] {
  const file = (id: string, label: string, thread: number, opened: number): DeskGlanceFile => ({ ...OUTPUTS.notes, id, label, seen: true, device_id: "local", checkout: PROJECT.path, path: `${PROJECT.path}/${label}`, pane_id: null, thread, bot: BOT, opened_at_unix_ms: opened });
  if (state === "first" || state === "outside-codes") return [];
  if (state === "returned") return [file("f-plan", "구성안.md", TALK, at("10:42")), file("f-raw", "댓글-원문.csv", 129, at("10:36")), file("f-comments", "댓글-분류.md", 129, at("10:30")), file("f-thumbs", "썸네일-후보.html", 127, at("17:40", 1)), file("f-script", "대본.md", 126, at("12:00", 3))];
  return [file("f-comments", "댓글-분류.md", 129, at("10:07")), file("f-thumbs", "썸네일-후보.html", 127, at("17:40", 1))];
}

function week(now: number) {
  const days = [900_000, 1_900_000, 300_000, 1_200_000, 4_300_000, 1_700_000, 2_000_000].map((micro_usd, index) => ({ date: new Date(now - (6 - index) * DAY).toISOString().slice(0, 10), micro_usd }));
  return { bot: BOT, micro_usd: 12_300_000, tokens: 1_100_000, days, models: [], models_more: 0, projects: [], projects_more: 0, costly: [], threads: 9, replies: 31, sessions: 14, worked_ms: 60 * MINUTE, missions: 1, missions_ended: 0, unpriced_agents: [], partial: false, waiting: false, stale: false, limited: false };
}

export function HideBotTalkScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = (params.get("state") ?? "talk") as SceneState;
  if (!HIDE_BOT_TALK_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown Hide Bot conversation scene ${state}`);
  const now = useMemo(() => Date.now(), []);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    const at = clockOf(state, now);
    const shown = drawn(state, now);
    const cards = state === "waits" || state === "records" ? [job(now)] : [];
    // Drawn before any talk, the bot has neither a start folder nor work of its own yet.
    const fresh = state === "first" || state === "outside-codes";
    const kept = fresh ? { ...DESK, bots: [{ ...MARKETING, project: null, threads: 0, running: 0 }] } : shown.agents ? { ...DESK, agents: shown.agents } : DESK;
    // 개요's `모두 n ›` keeps the 스레드 tab's 거르기 on the talk from outside, as the core would.
    const desk = state === "outside" || state === "outside-codes" ? { ...kept, lane: { ...kept.lane, bot_opened: { [BOT]: { kind: "outside" } } } } : kept;
    const outside = state === "returned" || state === "outside" || state === "threads-tab" ? outsideTalk(at) : null;
    // The afternoon's drawings count threads the scene holds no row of.
    const counted = fresh ? null : state === "returned" || state === "outside" ? { listed: 43, video: 39 } : state === "threads-tab" ? null : { listed: 42, video: 38 };
    const first = section(shown.rows, shown.asks, shown.resting ?? [], shown.talk, now, outside, counted);
    let current = first;
    configureDeskThreadCalls((event) => {
      const { request_id, call } = (event as unknown as { payload: { request_id: string; call: DeskThreadCall } }).payload;
      const page = "read" in call && "thread" in call.read ? pageOf(shown, call.read.thread, cards, current) : null;
      queueMicrotask(() => receiveDeskThreadResult(page ? { request_id, ok: true, value: page } : { request_id, ok: false, code: "thread_not_found" }));
      return true;
    });
    useShellStore.setState({
      connection: "live", agents: [], desk, deskThreads: first, deskLive: { threads: shown.live },
      deskJobs: { jobs: cards, workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: files(state, at) } },
      rest: {
        ui_state: { interface_language: "ko", agent_logo_mode: "shown" },
        navigator: { siblings_shown: 3, devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac", agent_scope: { raised: [], desk_asks: [] } }], workspaces: [{ id: PROJECT.id, label: PROJECT.label, path: PROJECT.path, device_id: "local", registered: true, temporary: false, checkouts: [checkout] }] },
        missions: { items: shown.missions },
      },
      access: accessOf(state, now), pairing: NOTHING_UNDER_WAY, usage: { nodes: [{ bots: fresh ? [] : [week(now)], projects_failed: false, agents: [] }] }, automations: { items: fresh ? [] : automations(now) },
    } as never);
    useUiStore.setState({ screen: { kind: "desk" }, overviewOpen: false, deskRoom: shown.room, deskBoxes: shown.boxes });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    const { later } = shown;
    const timer = later && setTimeout(() => {
      current = section([...shown.rows, ...later.rows], later.asks, [], shown.talk, now, outside, counted);
      useShellStore.setState({ deskThreads: current, deskLive: { threads: later.live } });
    }, 600);
    return () => {
      if (timer) clearTimeout(timer);
      configureDeskThreadCalls(null);
    };
  }, [state, theme, now]);
  return (
    <TooltipProvider>
      <div className="flex h-screen min-h-0 bg-background text-foreground" data-hide-bot-talk-scene={state}><DeskScreen actions={actions} /></div>
    </TooltipProvider>
  );
}
