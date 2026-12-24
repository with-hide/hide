// A bot's automations in its room (round-3, mission-169 scenarios S1-S17, Doop page dOZAuOWzZh): the real room over the
// sections the core sends, in the wire's own shape, with invented rows. The conversation's page and an automation's thread
// are answered here as the core answers `desk_thread_call` `read`; nothing leaves the page.

import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { DeskScreen } from "../DeskScreen";
import { TooltipProvider } from "../components/ui/tooltip";
import { configureDeskThreadCalls, receiveDeskThreadResult, type DeskThreadCall } from "../deskThreadCall";
import { DESK_ROOM_CLOSED, openBot, openThread, selectTab } from "../deskRoom";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { NOTHING_UNDER_WAY } from "../pairing";
import type { Automation, DeskAgent, DeskBot, DeskCheck, DeskItem, DeskSection, DeskThreadAsk, DeskThreadPage, DeskThreadRow, DeskThreadsSection } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";

export const BOT_AUTOMATION_SCENES = [
  { state: "made", label: "S1 · 말로 다 말한 부탁: 답 아래 완성 카드, 개요의 다가오는 자동화 줄" },
  { state: "draft", label: "S2 ① · 빈칸이 있는 부탁: 초안 카드, 언제 줄만 강조, 등록 단추 흐림; 오른쪽 자동화 탭" },
  { state: "registered", label: "S2 ② · 등록하고 지금 한 번: 그 자리의 완성 카드와 ⚡ 스레드 줄, 오른쪽에 스레드 170 (첫 회차)" },
  { state: "edited", label: "S3 ② · 말로 고치기: 봇의 답 아래 새 카드(긴 할 일은 두 줄과 더 보기, 자세히의 못 봄 기준), 앞 카드는 바뀜 · 새 카드 아래" },
  { state: "empty", label: "S4 ① · 자동화가 하나도 없는 봇: 예시 셋" },
  { state: "told", label: "S6 ① · 볼 게 있는 회차: 메인 봇의 글 머리에 그 자동화의 ⚡ 스레드 이름" },
  { state: "quiet", label: "S5 · 조용한 회차: 스레드 170 안에서 날짜 줄과 접힌 한 줄" },
  { state: "call", label: "S7 ② · 매번 울리기: 입력칸 위 울림, [했어] [30분 뒤에 다시]" },
  { state: "asks", label: "S12 ① · 로그인 풀림: 입력칸 위 ⚡ 물음, 스레드 170 안의 같은 물음" },
  { state: "answer", label: "직접 쓰기 · 스레드 하나를 깨우는 자동화 둘, 질문은 물은 쪽 줄에만: 직접 쓰기가 입력칸에 띠를 놓고 ×가 치워요" },
  { state: "stopped", label: "S13 ② · 못 봄 세 번: 입력칸 위 멈춤 물음 [다시 켜기]" },
  { state: "checks", label: "확인할 것 · 스레드, 메인 봇, 멈춘 스레드가 입력칸 위 한 자리에: 하나만 펼치고 나머지는 한 줄, 결과 글 머리에 스레드 이름" },
  { state: "groups", label: "S16 ② · 자동화 탭: 할 말 있음 · 켜짐(다음 도는 순) · 꺼짐(켜기) · 끝남(접힘)" },
  { state: "overview", label: "S17 ① · 개요: 지금, 다가오는 자동화 셋" },
] as const;

type SceneState = (typeof BOT_AUTOMATION_SCENES)[number]["state"];

export const MINUTE = 60_000;
export const HOUR = 60 * MINUTE;
export const DAY = 24 * HOUR;
const BOT = "creator";
/** The bot's lasting conversation, numbered past every thread as the core numbers it. */
export const TALK = 4_503_599_627_370_497;
/** The automation's one thread (S2, S5). */
const THREAD = 170;

export const AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus 5.5" }], efforts: [{ id: "high", label: "high" }] },
];
const CREATOR: DeskBot = { id: BOT, name: "크리에이터", default: false, look: { animal: "fox", color: "slate" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high", selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 14, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6 };
export const DESK: DeskSection = { selection: { agent: "claude", model: null, effort: null }, agents: AGENTS, settings: { enabled: true, location: "desk", threads_cap: null }, lane: { view_width: null, session_width: null }, bots: [CREATOR] } as DeskSection;

const METHOD = { line: "내 브라우저(Aside)로 질문 게시판의 \"미답변\"을 봐요", steps: ["내 브라우저(Aside)로 인프런 강의 관리의 질문 게시판을 열어요.", "\"미답변\"만 골라요.", "제목, 올린 날, 링크를 모아 어제 목록과 견줘요."], miss: "로그인 화면이 나오거나 게시판이 안 열리면 못 봄으로 남겨요." };
const daily = (time: string) => ({ kind: "daily", time }) as const;

export function automation(id: string, name: string, extra: Partial<Automation>, bot = BOT): Automation {
  return { id, name, task: "하네스 강의 질문 중 아직 답 안 한 것 찾기", schedule: daily("09:00"), reads_as: daily("09:00"), next_run_at_unix_ms: null, agent: { kind: "claude" }, bot: { id: bot }, running: false, done: false, unseen: 0, records: [], ...extra };
}

/** The runs of one automation in its one thread, newest first, each ended its own way, and one whose thread was deleted; the thread itself is done now, or `asking` for its newest run, which still goes. */
export function oneThreadRuns(now: number, bot = BOT, asking = false): Extract<Automation["records"][number], { kind: "run" }>[] {
  const run = (number: number, state: "running" | "succeeded" | "failed" | "stopped", minutes: number, thread = THREAD) => {
    const at = now - (6 - number) * DAY;
    return { kind: "run" as const, number, trigger: "scheduled" as const, due_unix_ms: at, started_at_unix_ms: at, ...(state === "running" ? {} : { ended_at_unix_ms: at + minutes * MINUTE }), state, attempt: 1, opened: false, resumable: false, conversation_missing: false, seen: true, thread: { number: thread, bot, state: thread !== THREAD ? null : asking ? "asking" as const : "done" as const, item: number * 10 } };
  };
  return [...(asking ? [run(6, "running", 0)] : []), run(5, "succeeded", 3), run(4, "failed", 1), run(3, "stopped", 2), run(2, "succeeded", 4), run(1, "succeeded", 3, THREAD - 30)];
}

export function row(number: number, now: number, title: string, extra: Partial<DeskThreadRow> = {}, bot = BOT): DeskThreadRow {
  const at = now - (200 - number) * MINUTE;
  return {
    number, bot, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at, agent: "claude",
    title, text: title, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1,
    projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at, ...extra,
  };
}

/** What the scene's room holds in one state: the conversation's items, the threads under them, the automations and what is open. */
export type Case = { items: DeskItem[]; rows: DeskThreadRow[]; asks: DeskThreadAsk[]; /** What waits over the main box. */ checks?: DeskCheck[]; automations: Automation[]; thread: DeskThreadPage | null; tab: "overview" | "automations" | "threads" };

export const user = (id: number, at: number, text: string): DeskItem => ({ kind: "user", id, text, at_ms: at, mentions: [], attachments: [] });
export const reply = (id: number, at: number, text: string, extra: Partial<Extract<DeskItem, { kind: "reply" }>> = {}): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: at, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...extra });

/** A question over the main box, its automation's bolt beside its thread's name. */
const waits = (thread: number, item: number, title: string, since: number, question: string, choices: string[], extra: Partial<DeskCheck> = {}): DeskCheck => ({ id: `desk:${thread}:${item}`, thread, title, since_unix_ms: since, folds: true, automation: true, what: { kind: "question", question, choices, item, writes: true }, ...extra });

function sceneCase(state: SceneState, now: number): Case {
  const at = (minutes: number) => now - minutes * MINUTE;
  const asked = "인프런 하네스 강의에 새 질문들 중에 아직 답 안 한 거 있으면 매일 알려줘";
  const talk = [user(1, at(120), "유튜브 쇼츠 썸네일 문구 세 개만 더 뽑아 줘"), reply(2, at(119), "세 개 뽑아서 스레드에 올려 둘게요.")];
  const threadRow = (extra: Partial<DeskThreadRow>) => row(THREAD, now, "인프런 질문 확인", { opener: { kind: "automation", id: "inflearn", name: "인프런 질문 확인", day: "" }, origin: { conversation: TALK, item: 4, opened_by: "bot", asked_in: "conversation" }, replies: 1, ...extra });
  const quiet = automation("youtube", "유튜브 댓글", { schedule: { kind: "every_minutes", minutes: 30 }, reads_as: { kind: "every_minutes", minutes: 30 }, next_run_at_unix_ms: now + 20 * MINUTE, thread: { number: 175, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: at(10), outcome: "nothing" }, quiet: 18, found_at_unix_ms: now - 2 * DAY } });
  const ads = automation("ads", "광고 성과", { schedule: daily("10:00"), reads_as: daily("10:00"), next_run_at_unix_ms: now + 50 * MINUTE, thread: { number: 122, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: now - DAY + MINUTE, outcome: "found", note: "광고 관리자 열림 · 어제 클릭률 2.1%" } } });
  const ep03 = automation("ep03", "EP03 최종 정리", { schedule: { kind: "once", date: "2026-12-22", time: "10:00" }, reads_as: { kind: "once", date: "2026-12-22", time: "10:00" }, next_run_at_unix_ms: now + 3 * DAY });
  const base: Case = { items: talk, rows: [row(169, now, "쇼츠 썸네일 문구", { origin: { conversation: TALK, item: 2, opened_by: "bot", asked_in: "conversation" }, summary: "후보 9개 중 셋 고르는 중" })], asks: [], automations: [quiet, ads, ep03], thread: null, tab: "automations" };
  const made = automation("inflearn", "인프런 질문 확인", { method: METHOD, next_run_at_unix_ms: now + 11 * HOUR, origin: { thread: TALK, item: 4, draft: 0 }, thread: { number: THREAD, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: at(2), outcome: "found", note: "게시판 열림 · 미답변 3개" } } });
  switch (state) {
    case "made":
      return {
        ...base, tab: "overview",
        items: [...talk, user(3, at(1), "평일 아침 9시에 어제 머지된 PR이랑 새 이슈 정리해줘"), reply(4, at(0), "평일 아침마다 정리할게요.")],
        automations: [automation("morning", "아침 정리", { task: "어제 머지된 PR과 새 이슈 정리", schedule: { kind: "weekdays", time: "09:00" }, reads_as: { kind: "weekdays", time: "09:00" }, next_run_at_unix_ms: now + 19 * HOUR, method: { line: "gh로 어제 머지된 PR과 새 이슈 목록을 봐요", steps: ["gh pr list --state merged로 어제 머지된 PR을 봐요.", "gh issue list로 새 이슈를 봐요."] }, origin: { thread: TALK, item: 4 } }), quiet, ads],
      };
    case "draft":
      return {
        ...base,
        items: [...talk, user(3, at(1), asked), reply(4, at(0), "이렇게 할게요. **몇 시에 볼지만** 골라 주세요.", { automation_drafts: [{ name: "인프런 질문 확인", task: "하네스 강의 질문 중 아직 답 안 한 것 찾기", bot: { id: BOT }, method: METHOD }] })],
      };
    case "registered":
    case "quiet":
    case "asks": {
      const items = [...talk, user(3, at(5), asked), reply(4, at(4), "이렇게 할게요. **몇 시에 볼지만** 골라 주세요.", { automation_drafts: [{ name: "인프런 질문 확인", task: "하네스 강의 질문 중 아직 답 안 한 것 찾기", bot: { id: BOT }, method: METHOD }] })];
      const run = (id: number, when: number, number: number, outcome?: "found" | "nothing" | "unchecked", note?: string): DeskItem => ({ kind: "user", id, text: "하네스 강의 질문 중 아직 답 안 한 것 찾기", at_ms: when, mentions: [], attachments: [], author: { kind: "automation", id: "inflearn", name: "인프런 질문 확인", day: "", run: { number, ...(outcome ? { outcome } : {}), ...(note ? { note } : {}) } } });
      // The first run went days before the later ones, as a daily automation's do.
      const firstAt = state === "registered" ? 0 : 5 * DAY / MINUTE;
      const first = [run(2, at(firstAt + 3), 1, "found", "게시판 열림 · 미답변 3개"), reply(3, at(firstAt + 2), "확인 방법을 정했어요. 질문 게시판을 열고 \"미답변\"만 골라 제목, 올린 날, 링크를 모아요. 로그인 화면이 나오면 못 봄으로 남겨요.\n\n답 안 한 질문 3개\n1. CLAUDE.md가 길어지면 어떻게 나누나요? · 5일 전\n2. 훅에서 테스트를 돌리면 느려지나요? · 3일 전\n3. 서브에이전트 결과를 어디에 모으나요? · 어제")];
      const later = state === "registered" ? [] : state === "quiet"
        ? [run(5, now - 3 * DAY, 2, "found", "미답변 4개"), reply(6, now - 3 * DAY + MINUTE, "답 안 한 질문 4개. 어제 것 3개는 \"어제부터\", 새로 1개: \"서브에이전트 쓰면 비용이 얼마나 늘어요?\""), run(7, now - 2 * DAY, 3, "nothing", "답 안 한 질문 없음"), reply(8, now - 2 * DAY + MINUTE, "없어요."), run(9, now - DAY, 4, "nothing", "답 안 한 질문 없음"), reply(10, now - DAY + MINUTE, "없어요.")]
        : [run(5, at(2), 5), reply(6, at(1), "질문 게시판을 열었더니 로그인 화면이 나왔어요."), { kind: "ask", id: 7, question: "인프런 로그인이 풀려서 오늘은 못 봤어요. 브라우저에서 다시 로그인하면 바로 이어서 볼게요.", choices: ["다시 로그인했어", "오늘은 건너뛰기"], session: null, at_ms: at(1), answer: null, replaced: false } as DeskItem];
      const asking = state === "asks";
      const opened = threadRow({ replies: asking ? 6 : 2, state: asking ? "asking" : "done", mark: asking ? "turn" : "quiet" });
      const page: DeskThreadPage = {
        row: opened, agent: "claude", model: null, effort: null, profile: null,
        head: { item: 1, text: "", mentions: [], attachments: [], at_unix_ms: at(3), is_start: true, author: { kind: "operator" } },
        start: { item: 4, text: "이렇게 할게요. 몇 시에 볼지만 골라 주세요.", mentions: [], attachments: [], at_unix_ms: at(4), author: { kind: "bot", id: BOT, name: "크리에이터" }, agent: "claude" },
        items: [...first, ...later], more: false,
        queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [],
      } as DeskThreadPage;
      const ask = asking ? { item: 7, question: "인프런 로그인이 풀려서 오늘은 못 봤어요. 브라우저에서 다시 로그인하면 바로 이어서 볼게요.", choices: ["다시 로그인했어", "오늘은 건너뛰기"], at_ms: at(1) } : undefined;
      const inflearn = { ...made, thread: { number: THREAD, bot: BOT, state: asking ? "asking" as const : "done" as const, ...(ask ? { ask } : {}) }, ...(state === "quiet" ? { outcomes: { last: { at_unix_ms: now - DAY, outcome: "nothing" as const }, quiet: 2, found_at_unix_ms: now - 3 * DAY } } : {}) };
      return {
        ...base, items, rows: [...base.rows, opened], automations: [inflearn, quiet, ads, ep03], thread: page, tab: "threads",
        checks: asking ? [waits(THREAD, 7, "인프런 질문 확인", at(1), "인프런 로그인이 풀려서 오늘은 못 봤어요. 브라우저에서 다시 로그인하면 바로 이어서 볼게요.", ["다시 로그인했어", "오늘은 건너뛰기"])] : [],
        asks: asking ? [{ id: `desk:${THREAD}:7`, thread: THREAD, bot: BOT, title: "인프런 질문 확인", since_unix_ms: at(1), ask: { kind: "question", line: "인프런 로그인이 풀려서 오늘은 못 봤어요" }, menu: { replies: 0, unread: false, running: 0 } }] : [],
      };
    }
    case "edited": {
      const task = "하네스 강의 질문 중 아직 답 안 한 것과 내가 아직 안 본 새 글을 찾아, 새로 생긴 것만 골라 제목과 올린 날을 한두 줄로 알려 줘요. 어제 알린 것은 다시 말하지 않아요.";
      const edited = { ...made, task, method: { ...METHOD, line: "질문 게시판의 \"미답변\"과 \"새 글\" 표시를 봐요" } };
      return {
        ...base, tab: "automations",
        items: [...talk, user(3, at(12), asked), reply(4, at(11), "이렇게 할게요. **몇 시에 볼지만** 골라 주세요.", { automation_drafts: [{ name: "인프런 질문 확인", task: "하네스 강의 질문 중 아직 답 안 한 것 찾기", bot: { id: BOT }, method: METHOD }] }), user(5, at(1), "미답변 말고 내가 안 본 것도 같이 봐줘"), reply(6, at(0), "할 일을 고쳤어요. 내일부터 같이 볼게요.", { changed_automations: ["inflearn"] })],
        rows: [...base.rows, threadRow({ replies: 2 })], automations: [edited, quiet, ads],
      };
    }
    case "told":
      return {
        ...base, tab: "overview",
        items: [...talk, user(3, at(3 * DAY / MINUTE), asked), reply(4, at(3 * DAY / MINUTE - 1), "매일 09:00에 볼게요."), reply(8, at(0), "답 안 한 질문 4개예요. 새로 1개: \"서브에이전트 쓰면 비용이 얼마나 늘어요?\"", { automation_threads: [THREAD] })],
        rows: [...base.rows, threadRow({ replies: 2, summary: "답 안 한 질문 4개 · 새로 1개" })], automations: [made, quiet, ads],
      };
    case "empty":
      return { ...base, automations: [] };
    case "call": {
      const items = [...talk, user(3, at(11 * 60), "내일 아침 9시에 세무사한테 서류 보내야 해. 나 좀 불러줘"), reply(4, at(11 * 60 - 1), "내일 9시에 부를게요.")];
      const call = automation("tax", "세무사 서류 보내기", { task: "세무사에게 서류 보낼 시간을 알려 주기", schedule: { kind: "once", date: "2026-12-19", time: "09:00" }, reads_as: { kind: "once", date: "2026-12-19", time: "09:00" }, notify: "call", method: { line: "부를 때 지난주에 정리한 파일 3개를 같이 보여 줘요" }, origin: { thread: TALK, item: 4 }, thread: { number: 172, bot: BOT, state: "asking", ask: { item: 3, question: "세무사 서류 보낼 시간이에요. 지난주에 정리한 파일 3개는 파일 탭에 열어 뒀어요.", choices: ["했어", "30분 뒤에 다시"], at_ms: at(0), call: true } } });
      return { ...base, checks: [waits(172, 2, "세무사 서류 보내기", at(0), "세무사한테 서류 보낼 시간이에요.", ["했어", "30분 뒤에 다시"], { what: { kind: "question", question: "세무사한테 서류 보낼 시간이에요.", choices: ["했어", "30분 뒤에 다시"], item: 2, writes: false } })], items, rows: [...base.rows, row(172, now, "세무사 서류 보내기", { opener: { kind: "automation", id: "tax", name: "세무사 서류 보내기", day: "" }, origin: { conversation: TALK, item: 4, opened_by: "bot", asked_in: "conversation" }, state: "asking", mark: "turn" })], automations: [call, quiet, ads], asks: [{ id: "desk:172:3", thread: 172, bot: BOT, title: "세무사 서류 보내기", since_unix_ms: at(0), ask: { kind: "question", line: "세무사 서류 보낼 시간이에요." }, menu: { replies: 0, unread: false, running: 0 } }] };
    }
    case "stopped": {
      const stopped = { ...made, paused: { reason: "unchecked" as const, at_unix_ms: at(1) }, outcomes: { last: { at_unix_ms: at(1), outcome: "unchecked" as const, note: "게시판 주소가 열리지 않았어요" }, unchecked: 3 } };
      return { ...base, checks: [{ id: `desk:${THREAD}:${at(1)}`, thread: THREAD, title: "인프런 질문 확인", since_unix_ms: at(1), folds: true, automation: true, what: { kind: "automation_stopped", id: "inflearn", reason: "unchecked", note: "게시판 주소가 열리지 않았어요" } }], items: [...talk, user(3, at(3 * DAY / MINUTE), asked), reply(4, at(3 * DAY / MINUTE - 1), "매일 09:00에 볼게요.")], automations: [stopped, quiet, ads] };
    }
    case "checks": {
      const items = [
        ...talk,
        reply(3, at(6), "**썸네일 문구 후보 셋을 골라 뒀어요.** 첫 번째가 가장 짧고, 댓글에 자주 나온 말을 그대로 썼어요.", { automation_threads: [169] }),
        { kind: "ask", id: 4, question: "다음 영상은 언제 올릴까요?", choices: ["목요일", "다음 주"], session: null, at_ms: at(4), answer: null, replaced: false } as DeskItem,
      ];
      return {
        ...base, items, tab: "overview",
        checks: [
          waits(121, 3, "광고 예산 점검", at(9), "메타 광고 관리자 로그인이 풀려서 오늘 예산을 못 봤어요. 다시 로그인해 주실래요?", ["로그인했어요", "오늘은 건너뛰기"]),
          waits(TALK, 4, "크리에이터", at(4), "다음 영상은 언제 올릴까요?", ["목요일", "다음 주"], { automation: false }),
          { id: `desk:176:${at(2)}`, thread: 176, title: "2부 공개 준비", since_unix_ms: at(2), folds: true, what: { kind: "stopped", limit: { agent: "codex", opens_at_unix_ms: now + 27 * 24 * 60 * MINUTE } } },
        ],
      };
    }
    case "groups": {
      const asking = automation("budget", "광고 예산 점검", { schedule: daily("10:00"), reads_as: daily("10:00"), thread: { number: 121, bot: BOT, state: "stopped" }, paused: { reason: "unchecked", at_unix_ms: at(30) }, outcomes: { last: { at_unix_ms: at(30), outcome: "unchecked", note: "로그인 화면" }, unchecked: 3 } });
      const found = { ...made, outcomes: { last: { at_unix_ms: at(8), outcome: "found" as const, note: "답 안 한 4개" } } };
      const clicks = { ...ads, schedule: daily("09:00"), reads_as: daily("09:00"), outcomes: { last: { at_unix_ms: at(6), outcome: "found" as const, note: "클릭률 1.2%" } } };
      const publish = automation("publish", "2부 공개 알림", { schedule: { kind: "every_hours", hours: 1, time: "00:00" }, reads_as: { kind: "every_hours", hours: 1, time: "00:00" }, until: { done: "2부가 공개되면" }, next_run_at_unix_ms: now + 40 * MINUTE, thread: { number: 176, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: at(20), outcome: "nothing", note: "아직 비공개" } } });
      const off = automation("news", "강의 새소식 초안", { schedule: { kind: "weekly", days: ["mon"], time: "10:00" }, reads_as: { kind: "weekly", days: ["mon"], time: "10:00" }, thread: { number: 118, bot: BOT, state: "done" }, paused: { reason: "operator", at_unix_ms: now - 5 * DAY } });
      const call = automation("tax", "세무사 서류 보내기", { schedule: { kind: "once", date: "2026-12-24", time: "09:00" }, reads_as: { kind: "once", date: "2026-12-24", time: "09:00" }, notify: "call", next_run_at_unix_ms: now + 5 * DAY });
      const ended = [1, 2, 3, 4].map((index) => automation(`ended-${index}`, `지난 일 ${index}`, { thread: { number: 100 + index, bot: BOT, state: "done" }, ended_at_unix_ms: now - index * DAY }));
      return { ...base, automations: [asking, found, clicks, quiet, publish, off, call, ep03, ...ended] };
    }
    case "answer": {
      const thread = { number: 121, bot: BOT, state: "asking" as const, ask: { id: "desk:121:3", question: "지난 영상 댓글 정리도 매주 같이 할까요?", at_ms: at(3) } };
      return {
        ...base,
        checks: [waits(121, 3, "광고 예산 점검", at(3), "지난 영상 댓글 정리도 매주 같이 할까요?", [])],
        items: [...talk, user(3, at(12), "광고 예산은 매일 봐 줘"), reply(4, at(11), "매일 10시에 보고, 볼 게 있으면 여기에 알려 드릴게요.")],
        rows: [...base.rows, row(121, now, "광고 예산 점검", { state: "asking", mark: "turn" })],
        automations: [ads, automation("budget", "광고 예산 점검", { schedule: daily("10:00"), reads_as: daily("10:00"), thread }), automation("report", "광고 주간 보고", { schedule: daily("11:00"), reads_as: daily("11:00"), next_run_at_unix_ms: now + 100 * MINUTE, thread: { number: 121, bot: BOT, state: "asking" } })],
      };
    }
    case "overview":
      return {
        ...base, tab: "overview",
        rows: [...base.rows, row(121, now, "광고 예산 점검", { opener: { kind: "automation", id: "budget", name: "광고 예산 점검", day: "" }, state: "asking", mark: "turn" }), row(169, now, "쇼츠 썸네일 문구", { state: "working", mark: "waiting", summary: "후보 9개 중 셋 고르는 중" })],
        asks: [{ id: "desk:121:3", thread: 121, bot: BOT, title: "광고 예산 점검", since_unix_ms: at(10), ask: { kind: "question", line: "메타 광고 관리자 로그인이 풀렸어요" }, menu: { replies: 0, unread: false, running: 0 } }],
        automations: [{ ...ads, next_run_at_unix_ms: now + 10 * MINUTE }, quiet, ep03, automation("budget", "광고 예산 점검", { schedule: daily("10:00"), reads_as: daily("10:00"), thread: { number: 121, bot: BOT, state: "asking", ask: { item: 3, question: "메타 광고 관리자 로그인이 풀렸어요", choices: ["다시 로그인했어"], at_ms: at(10) } } })],
      };
  }
}

/** The section a core would send for the case's rows: a thread in 내 차례, then 작업 중, as the scene's stand-in. */
export function section(rows: DeskThreadRow[], asks: DeskThreadAsk[], bot = BOT, checks: DeskCheck[] = []): DeskThreadsSection {
  const asking = asks.map((ask) => ask.thread);
  const active = rows.filter((one) => ["thinking", "waiting", "working"].includes(one.state)).map((one) => one.number);
  const counts = { asking: asking.length, reads: 0, active: active.length };
  const talk: DeskThreadRow = { ...row(1, Date.now(), ""), number: TALK, source: "conversation" };
  return {
    bots: [{ bot, checks, conversation: talk, unread: false, turn: asking.length > 0, counts, more: false, parts: [], listed: rows.length, outside: [], desk: TALK, rows_rev: 1, opened: { room: rows.length, automation: 0, outside: 0 }, outside_unread: false }],
    rows, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts, asking, active, reads: [], sources: [], resting: [], unread: false, asks, unreadable: false,
  } as DeskThreadsSection;
}

/** Answers the window's reads as the core does: the conversation's page, and the automation's thread's. */
export function answerReads(shown: Case, now: number): void {
  const talk: DeskThreadPage = {
    row: { ...row(1, now, ""), number: TALK, source: "conversation" }, agent: "claude", model: null, effort: null, profile: null,
    head: { item: 0, text: "", mentions: [], attachments: [], at_unix_ms: now - 3 * HOUR, is_start: true, author: { kind: "operator" } },
    items: shown.items, more: false, threads: shown.rows.filter((one) => one.origin?.conversation === TALK),
    queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [],
  } as DeskThreadPage;
  configureDeskThreadCalls((event) => {
    const { request_id, call } = (event as unknown as { payload: { request_id: string; call: DeskThreadCall } }).payload;
    const asked = "read" in call && "thread" in call.read ? call.read.thread : null;
    const value = asked === TALK ? talk : asked !== null && shown.thread?.row.number === asked ? shown.thread : null;
    queueMicrotask(() => receiveDeskThreadResult(value ? { request_id, ok: true, value } : { request_id, ok: false, code: "thread_not_found" }));
    return true;
  });
}

/**
 * Seeds the window's stores with the room `shown` of the bot `bot` and opens it, its thread at the right or its tab;
 * answers the cleanup that stops answering the window's reads.
 */
export function showRoom(shown: Case, desk: DeskSection, bot: string, theme: "dark" | "light", now: number): () => void {
  answerReads(shown, now);
  useShellStore.setState({
    connection: "live", agents: [], desk, deskThreads: section(shown.rows, shown.asks, bot, shown.checks),
    deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } }, deskLive: null,
    rest: { ui_state: { interface_language: "ko", agent_logo_mode: "shown" }, navigator: { siblings_shown: 3, devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac", agent_scope: { raised: [], desk_asks: shown.asks.map((ask) => ask.thread) } }], workspaces: [] } },
    access: { machine: "gallery", limit: 16, pending: [], invites: [], connections: [] },
    pairing: NOTHING_UNDER_WAY,
    usage: { nodes: [{ bots: [], projects_failed: false, agents: [] }] },
    automations: { items: shown.automations, unseen: 0 },
  } as never);
  const front = openBot(DESK_ROOM_CLOSED, bot);
  const room = shown.thread ? openThread(front, shown.thread.row.number, bot) : selectTab(front, shown.tab);
  useUiStore.setState({ screen: { kind: "desk" }, overviewOpen: false, deskRoom: room } as never);
  document.documentElement.classList.toggle("dark", theme === "dark");
  document.documentElement.classList.toggle("light", theme === "light");
  return () => void configureDeskThreadCalls(null);
}

export function BotAutomationScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = (params.get("state") ?? "made") as SceneState;
  if (!BOT_AUTOMATION_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown bot automation scene ${state}`);
  const now = useMemo(() => Date.now(), []);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => showRoom(sceneCase(state, now), DESK, BOT, theme, now), [state, theme, now]);
  return (
    <TooltipProvider>
      <div className="flex h-screen min-h-0 bg-background text-foreground" data-bot-automation-scene={state}>
        <DeskScreen actions={actions} />
      </div>
    </TooltipProvider>
  );
}
