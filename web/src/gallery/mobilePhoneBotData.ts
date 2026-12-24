// A bot's lasting conversation on the phone as the approved drawing has it (14-1 to 14-5), for the gallery's `phone-bot-talk*`
// scenes: what a computer's frames carry of it, with invented rows and no socket.

import type { PhoneAutomation, PhoneNotices, PhoneBot, PhoneBotAsk, PhoneItem, PhoneMission, PhoneThreadPage, PhoneThreadRow } from "../mobile/protocol";
import { noticeItem } from "../noticeStandIn";
import type { BotPage } from "../mobile/store";
import type { DeskAgent } from "../snapshot";

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

export const TALK = 100;
export const ASKING = 130;
/** The message the drawing's new thread starts from. */
export const START_ITEM = 7;

const MODELS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", profiles: [], models: [{ id: "opus", label: "Opus 5.5" }], efforts: [{ id: "high", label: "high" }] },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", profiles: [], models: [{ id: "gpt", label: "GPT-6.1" }], efforts: [] },
];
const PICK = { agent: "claude" as const, model: "opus", effort: "high", profile: null };

const held = (thread: number, page: PhoneThreadPage): BotPage => ({ thread, page, state: "ok", stale: false, older: [], olderMore: false, olderReading: false, olderFailed: false });

/** The frames and pages of the drawing's bot, its times counted back from now; `blocked` signs its agent out. */
export function phoneBotTalk(blocked = false) {
  const now = Date.now();
  const row = (number: number, title: string, minutes: number, over: Partial<PhoneThreadRow> = {}): PhoneThreadRow => ({
    number, bot: "marketing", at_unix_ms: now - minutes * MINUTE, last_at_unix_ms: now - minutes * MINUTE, moved_at_unix_ms: now - minutes * MINUTE, last_reply_at_unix_ms: now - minutes * MINUTE,
    agent: "claude", title, text: title, files: 0, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, line: null, ...over,
  });
  const from = (item: number, opened_by: "operator" | "bot" = "bot") => ({ origin: { conversation: TALK, item, opened_by, asked_in: "conversation" as const } });
  const asking = row(ASKING, "첫 장면 정하기", 3, { ...from(3), state: "asking", mark: "turn" });
  const working = row(129, "지난 영상 댓글 분석", 2, { ...from(3), state: "thinking", mark: "going", working_line: "댓글 86개를 주제별로 나누는 중", replies: 0 });
  const mission = row(131, "예고편 만들기", 4, { ...from(9), state: "thinking", mark: "going", working_line: "명령 실행 중", missions: ["mission-trailer"] });
  // A thread the operator opened from their own message: its line stands right under the bubble at its right, no title, box or branch (Doop 23 A).
  const mine = row(132, "궁금한 질문 묶기", 9, { ...from(6, "operator"), unread: true, mark: "done", replies: 2, line: { kind: "text", text: "자주 나온 질문 다섯 개로 묶었어요" } });
  const rows: PhoneThreadRow[] = [
    row(124, "채널 소개 글 다듬기", 3 * 24 * 60, { line: { kind: "text", text: "짧은 버전으로 바꿈" } }),
    row(125, "경쟁 채널 구독자 변화", 3 * 24 * 60 - 30, { line: { kind: "text", text: "세 곳 모두 조금씩 늘어남" } }),
    row(126, "12월 영상 일정 짜기", 3 * 24 * 60 - 60, { line: { kind: "text", text: "네 편, 매주 목요일 공개" } }),
    row(127, "썸네일 문구 후보", 25 * 60, { line: { kind: "text", text: "두 번째 문구로 정함" } }),
    row(128, "새 댓글 확인 · 12-14", 24 * 60 + 20, { line: { kind: "text", text: "새로 답할 댓글 없음" }, automation: "새 댓글 확인" }),
    working, asking, mission, mine,
    row(90, "댓글에 뭐라고 답할지", 12, { source: "hotkey", line: { kind: "text", text: "짧게 고맙다고 해요" } }),
    ...["이번 주 조회수 보내 줘", "다음 공개일 확인", "채널 소개 글 보내 줘", "지난달 영상 목록"].map((title, index) => row(112 - index, title, 60 + index * 2_000, { outside: "connection", connection: "Hermes" })),
  ].sort((a, b) => a.number - b.number);
  const at = (minutes: number) => now - minutes * MINUTE;
  const said = (id: number, minutes: number, text: string): PhoneItem => ({ kind: "user", id, text, at_ms: at(minutes), mentions: [], files: [] });
  const reply = (id: number, minutes: number, text: string): PhoneItem => ({ kind: "reply", id, agent: "claude", text, at_ms: at(minutes), state: "done", sessions: [], missions: [] });
  const items: PhoneItem[] = [
    { ...reply(1, 0, "결과가 안 보여서 약해요. “3일 만에”처럼 숫자를 넣으면 나아질 거예요."), at_ms: now - DAY } as PhoneItem,
    said(2, 12, "다음 영상은 봇 자동화로 가자. 지난 영상 반응 보고 구성 좀 잡아 줘."),
    reply(3, 11, "영상 시작을 어떻게 할지 같이 정하면 좋겠어요. 그동안 지난 영상 댓글을 살펴볼게요."),
    said(6, 10, "사람들이 제일 궁금해하는 게 뭐야?"),
    reply(START_ITEM, 10, "아직 보는 중인데, “자고 일어나면 봇이 뭘 해 놓을 수 있나요?”라는 질문이 자주 보여요."),
    said(8, 8, "오 좋다. 예고편도 하나 만들어 줘."),
    reply(9, 8, "30초짜리로 만들게요."),
    { ...reply(12, 6, "썸네일 문구는 **두 번째 후보**로 정했어요. 가장 짧고 숫자가 앞에 와요."), automation_threads: [127] } as PhoneItem,
    said(10, 5, ["구성은 이렇게 가자. 지난번에 같이 정한 것까지 빠짐없이 다 넣었어.", "1. 처음 10초는 알림 온 폰 화면.", "2. 본론은 6분 안쪽.", "3. 자동화는 매일 14:00 새 댓글 확인.", "4. 결과가 스레드로 쌓이는 장면.", "5. 중간에 Hermes에서 조회수 묻기.", "6. 마지막은 다음 영상 예고.", "7. 자막은 한 줄 14자 안쪽."].join("\n")),
  ];
  const talkRow = row(TALK, "마케팅", 8, { source: "conversation", blocked: blocked ? "signed_out" : null });
  const bot: PhoneBot = {
    id: "marketing", name: "마케팅", default: false, look: { animal: "fox", color: "slate" }, agent: "claude", model: "Opus 5.5", effort: "high", selection: PICK, unread: false, turn: true, counts: { asking: 1, reads: 0, active: 2 }, more: false, rows_rev: 1, sources: [90],
    conversation: { number: TALK, rev: 1, row: talkRow }, listed: 8,
    checks: [
      { id: `desk:${ASKING}:4`, thread: ASKING, title: asking.title, since_unix_ms: at(10), folds: true, what: { kind: "question", question: "처음 10초를 어떻게 시작할까요?", choices: ["실제 사례로 시작", "기능 소개로 시작"], item: 4, writes: true } },
      { id: "desk:125:7", thread: 125, title: "경쟁 채널 구독자 변화와 이번 주 조회수를 표로 비교", since_unix_ms: at(6), folds: true, automation: true, what: { kind: "question", question: "통계 사이트에 다시 로그인해 주실래요?\n\n로그인이 풀려서 이번 주 숫자를 못 봤어요. 로그인하면 지난주 표에 이번 주를 이어 적고, 세 채널이 얼마나 늘었는지 한 줄로 알려 드려요. 표는 지난달과 같은 모양이고, 새로 생긴 채널 하나는 따로 적어요. 건너뛰면 다음 주에 두 주를 함께 적어요. 숫자가 급하지 않으면 건너뛰는 쪽을 권해요.", choices: ["로그인했어요", "이번 주는 건너뛰기"], item: 7, writes: true } },
      { id: `desk:126:${at(4)}`, thread: 126, title: "12월 영상 일정 짜기", since_unix_ms: at(4), folds: true, what: { kind: "stopped", limit: { agent: "grok", rolling_hours: 24 } } },
    ],
    outside: [{ place: "hotkey", threads: 1, last_at_unix_ms: at(12) }, { place: "connection", id: "hermes", name: "Hermes", threads: 4, last_at_unix_ms: at(60) }],
  };
  const head = { item: 1, text: "", mentions: [], files: [], at_unix_ms: at(0) };
  const talk = held(TALK, { row: talkRow, head: { ...head, is_start: true }, items, more: false, queued: [], selection: PICK });
  const ask: PhoneBotAsk = { id: `desk:${ASKING}:2`, thread: ASKING, bot: "marketing", title: asking.title, since_unix_ms: at(3), ask: { kind: "bot", line: "실제 사례와 기능 소개 중 어느 쪽으로 시작할까요?" } };
  const thread = held(ASKING, {
    row: asking, head: { ...head, item: 1, author: { kind: "bot", id: "marketing", name: "마케팅" } },
    start: { item: 3, text: "영상 시작을 어떻게 할지 같이 정하면 좋겠어요. 그동안 지난 영상 댓글을 살펴볼게요.", mentions: [], files: [], at_unix_ms: at(11), author: { kind: "bot", id: "marketing", name: "마케팅" }, agent: "claude" },
    items: [
      reply(2, 11, "처음 10초를 두 가지로 생각해 봤어요. “자는 동안 뭘 해 주나요?”라는 댓글이 많아서, 저는 아침에 받은 결과부터 보여 주는 쪽을 추천해요."),
      { kind: "ask", id: 4, question: "처음 10초를 어떻게 시작할까요?", choices: ["실제 사례로 시작", "기능 소개로 시작"], session: null, at_ms: at(10), answer: null, replaced: false },
    ],
    more: false, queued: [], selection: PICK, context: { used: 12_000, size: 200_000 },
  });
  const place = (number: number) => ({ kind: "bot" as const, device: "local", bot: "marketing", thread: number });
  const notices: PhoneNotices = { omitted: 0, needs_you: 1, items: [noticeItem("bot_thread_asks", place(ASKING), "needs_you"), noticeItem("bot_thread_working", place(129), "working"), noticeItem("bot_thread_working", place(131), "working")] };
  return { bot, bots: { bots: [bot], agents: MODELS.map((agent) => (blocked && agent.id === "claude" ? { ...agent, signed_in: false } : agent)), rows, omitted: 0, asks: [ask], unreadable: false }, talk, thread, notices };
}

/** The mission under `예고편 만들기`: two of five steps done, one at work. */
export function trailerMission(like: PhoneMission): PhoneMission {
  const step = like.nodes[0]!;
  const node = (key: string, title: string, status: PhoneMission["nodes"][number]["status"]) => ({ ...step, key, title, status });
  return { ...like, id: "mission-trailer", title: "30초 예고편", status: "running", decision: null, question: null, answer: null, asks: undefined, nodes: [node("a", "대본", "done"), node("b", "장면 고르기", "done"), node("c", "자막 넣는 중", "working"), node("d", "음악", "planned"), node("e", "내보내기", "planned")] };
}

/**
 * The drawing's bot with automations (round-3 S1, S2, S12, S17 phone frames, `phone-bot-auto*`): a reply holding a registered
 * card, a reply holding a draft whose 언제 is the blank, a question an automation's thread puts at the foot, and the list's groups.
 */
export function phoneBotAutomations(talk: BotPage): { talk: BotPage; automations: PhoneAutomation[] } {
  const now = Date.now();
  const at = (minutes: number) => now - minutes * MINUTE;
  const page = talk.page!;
  const items: PhoneItem[] = [
    ...page.items,
    { kind: "user", id: 20, text: "평일 아침 9시에 어제 머지된 PR이랑 새 이슈 정리해줘", at_ms: at(4), mentions: [], files: [] },
    { kind: "reply", id: 21, agent: "claude", text: "평일 아침마다 정리할게요.", at_ms: at(3), state: "done", sessions: [], missions: [] },
    { kind: "user", id: 22, text: "인프런 하네스 강의에 새 질문들 중에 아직 답 안 한 거 있으면 매일 알려줘", at_ms: at(2), mentions: [], files: [] },
    { kind: "reply", id: 23, agent: "claude", text: "이렇게 할게요. **몇 시에 볼지만** 골라 주세요.", at_ms: at(1), state: "done", sessions: [], missions: [], automation_drafts: [{ name: "인프런 질문 확인", task: "하네스 강의 질문 중 아직 답 안 한 것 찾기", bot: { id: "marketing" }, method: { line: "내 브라우저(Aside)로 질문 게시판의 \"미답변\"을 봐요", steps: ["질문 게시판을 열어요.", "\"미답변\"만 골라요."] } }] },
  ];
  const base = { running: false, unseen: 0, records: [] as PhoneAutomation["records"], bot: "marketing" };
  const automations: PhoneAutomation[] = [
    { ...base, id: "morning", name: "아침 정리", task: "어제 머지된 PR과 새 이슈 정리", schedule: { kind: "weekdays", time: "09:00" }, next_run_at_unix_ms: now + 19 * 60 * MINUTE, method: { line: "gh로 어제 머지된 PR과 새 이슈 목록을 봐요" }, origin: { thread: TALK, item: 21 } },
    { ...base, id: "budget", name: "광고 예산 점검", schedule: { kind: "daily", time: "10:00" }, next_run_at_unix_ms: null, thread: { number: 121, bot: "marketing", state: "asking", ask: { id: "desk:121:3", item: 3, question: "메타 광고 관리자 로그인이 풀려서 오늘은 못 봤어요. 다시 로그인하면 바로 이어서 볼게요.", choices: ["다시 로그인했어", "오늘은 건너뛰기"], at_ms: at(1) } } },
    // Wakes the same thread, whose question is the other's run's.
    { ...base, id: "report", name: "광고 주간 보고", schedule: { kind: "daily", time: "11:00" }, next_run_at_unix_ms: now + 100 * MINUTE, thread: { number: 121, bot: "marketing", state: "asking" } },
    { ...base, id: "inflearn", name: "인프런 질문 확인", schedule: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: now + 7 * 60 * MINUTE, thread: { number: 170, bot: "marketing", state: "done" }, outcomes: { last: { at_unix_ms: at(30), outcome: "found", note: "답 안 한 4개" } } },
    { ...base, id: "youtube", name: "유튜브 댓글", schedule: { kind: "every_minutes", minutes: 30 }, next_run_at_unix_ms: now + 20 * MINUTE, thread: { number: 175, bot: "marketing", state: "done" }, outcomes: { last: { at_unix_ms: at(10), outcome: "nothing" }, quiet: 18, found_at_unix_ms: now - 2 * DAY } },
    { ...base, id: "news", name: "강의 새소식 초안", schedule: { kind: "weekly", days: ["mon"], time: "10:00" }, next_run_at_unix_ms: null, thread: { number: 118, bot: "marketing", state: "done" }, paused: { reason: "operator", at_unix_ms: now - 5 * DAY } },
    { ...base, id: "tax", name: "세무사 서류 보내기", schedule: { kind: "once", date: "2026-12-24", time: "09:00" }, next_run_at_unix_ms: now + 5 * DAY, notify: "call" },
  ];
  return { talk: { ...talk, page: { ...page, items } }, automations };
}
