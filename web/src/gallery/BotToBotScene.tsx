// Bots talking to bots (PRD bot-to-bot-talk 3; Doop page `봇끼리 대화 · 기본 골격`, frames 1-7), drawn in the real room
// from the store: Hide's room with 마케팅 and 개발 beside it, a person's `@` in a room and in a thread, a bot calling a bot,
// the count used up and the bot settings. Every page is answered here as the core answers `desk_thread_call`; nothing
// leaves the page.

import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { DeskScreen } from "../DeskScreen";
import { TooltipProvider } from "../components/ui/tooltip";
import { botBox, EMPTY_BOX, type DeskBox } from "../deskBoxes";
import type { DeskItem } from "../desk";
import { configureDeskThreadCalls, receiveDeskThreadResult, type DeskThreadCall } from "../deskThreadCall";
import { DESK_ROOM_CLOSED, enterBox, openBot, openSettings, openThread, type DeskRoomWindow } from "../deskRoom";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { NOTHING_UNDER_WAY } from "../pairing";
import type { DeskBot, DeskDeviceBot, DeskSection, DeskThreadAsk, DeskThreadPage, DeskThreadRow, DeskThreadsSection } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { AGENTS } from "./deskSceneData";
import { CALLED_SCENES, calledMoment, isCalledScene } from "./calledBotData";
import { BUILD, deviceMoment } from "./deviceBotData";

export const BOT_TO_BOT_SCENES = [
  { state: "at-menu", label: "1 · @ in Hide's room: the 봇 group first, each bot's face, name and its role's first sentence, then the threads and projects" },
  { state: "at-menu-many", label: "1 · The same menu with 9 bots, 9 sessions, 18 threads and 12 projects: three of each, `n개 모두 보기` on each title, the bot called last first" },
  ...CALLED_SCENES,
  { state: "after-send", label: "2 · A thread from before a called bot answered in the room: my @마케팅 message with 마케팅's thread under it, its line and head wear 마케팅's face, `마케팅이 답해요`, its box says who gets my next words" },
  { state: "bot-calls-bot", label: "3 · Hide called 마케팅: `받으면 끝` and `주고받기 3 / 6`, each message `@로 깨움 · n` under its bot's face, the conclusion and where it went" },
  { state: "marketing-room", label: "4 · 마케팅's room: the thread it was called into is not listed; its answer links to Hide's thread" },
  { state: "count-used-up", label: "5 · The count used up: `주고받기 6 / 6`, the reply it stopped at, Hide's question with `3번 더 주고받기`, the line asking me to decide" },
  { state: "bot-settings", label: "6 · Bot settings: 역할 with its hint, and `봇끼리 주고받기 [− 6 +] 번까지`" },
  { state: "at-in-thread", label: "7 · @마케팅 inside Hide's thread: 마케팅 joined as a guest, its answer tagged `@로 부름`, the box's hint" },
  { state: "at-full", label: "7 · A sixth bot in a thread five bots already hold: dimmed with `방에서 부르면 새 스레드로 열려요`" },
  { state: "device-call", label: "Another device 1 · The Mac mini's 빌드 in the one 봇 group, its device before its role" },
  { state: "device-answer", label: "Another device 2 · 빌드's answer in my thread: its device beside its name, `맥미니의 빌드` at the head, its agent shown and set there" },
  { state: "device-approval", label: "Another device 3 · Its card: `빌드가 맥미니에서 이 일을 하려고 해요`, a 기기 line, the agent's own buttons" },
  { state: "device-approval-away", label: "Another device 3 · The same card while the Mac mini is away: dimmed, `맥미니가 연결되면 답할 수 있어요`" },
  { state: "device-drop", label: "Another device 4 · A short drop: one grey line, the box waits, the `@` menu's 빌드 dimmed and last with why" },
  { state: "device-lost", label: "Another device 5 · The Mac mini restarted and the work went: `이어서 시키기` or `그만하기`" },
  { state: "hide-lost", label: "This computer · Hide restarted and cut its own bot's work: the same question, `Hide가 꺼졌다 켜졌어요`" },
  { state: "device-refused", label: "Another device · A message its device refused, with why" },
  { state: "device-guest", label: "Another device · 빌드 as a guest in Hide's thread, its card under its own name" },
  { state: "device-question", label: "Another device · 빌드's question as a guest, read and not answered: its card and the thread's line name 빌드" },
] as const;

type SceneState = (typeof BOT_TO_BOT_SCENES)[number]["state"];

const MINUTE = 60_000;
const HIDE = "hide";
const MK = "marketing";
const DEV = "dev";
/** What fills the crowded `@` menu (`at-menu-many`) and a full thread (`at-full`): [name, role, animal, color] of the bots past the scene's three. */
const MORE_BOTS = [
  ["리서치", "경쟁 제품과 논문을 찾아 정리해요", "otter", "coral"],
  ["배포 점검", "서명, 공증, 스토어 심사를 봐요", "rabbit", "lavender"],
  ["고객 문의", "디스코드와 이슈의 질문에 답을 써요", "frog", "mustard"],
  ["강의", "강의 장표와 대본을 맡아요", "cat", "mustard"],
  ["릴스", "짧은 영상의 자막과 표지를 만들어요", "fox", "charcoal"],
  ["세금", "영수증을 분류하고 신고 자료를 모아요", "penguin", "slate"],
] as const;
const MANY_THREADS = ["1.6 변경 내역 정리", "받아쓰기 속도 재기", "탐색기 접기 확인", "서명 인증서 갱신", "기기 설치가 반복되는 문제", "공지 문구 맞추기", "출시 전 점검", "폰 알림이 두 번 오는 문제", "스레드 목록 정리", "자동화 회차 겹침", "봇 역할 문구", "맥미니 업데이트", "이슈 원인 찾기", "스크롤 멈춤", "릴리스 노트 초안", "설치 용량 줄이기", "플레이스토어 심사 답변", "주간 지표"];
const MANY_PROJECTS = ["hide", "hide-private", "creator", "presentation", "principles", "reels", "site", "campfire", "course", "notes", "tax-2026", "playground"];
const MANY_SESSIONS = ["Windows 빌드 구조 개선 탐색", "터미널 스크롤 멈춤 원인 조사", "잠든 에이전트 깨우기 PR", "사용량 표시 수정", "시험 빌드 지표 제외", "외부 PR 충돌 해결", "강의 3장 장표", "릴스 자막 교정", "문서 정리"];
/** Each room's lasting conversation, past every ordinary thread's number as the core numbers it. */
const TALK: Record<string, number> = { [HIDE]: 4_503_599_627_370_498, [MK]: 4_503_599_627_370_499 };
const PROJECT = { id: "ws-hide", label: "hide", path: "/Users/me/projects/hide" };

const face = (id: string, name: string, look: DeskBot["look"], words: string, role: string | null, extra: Partial<DeskBot> = {}): DeskBot => ({
  id, name, default: id === HIDE, look, look_picked: look !== null, photo: null, agent: "claude", model: "opus", effort: "high", selection: { agent: "claude", model: "opus", effort: "high" },
  project: { id: PROJECT.id, name: PROJECT.label, gone: false }, words, role, answer_style: "", talk_limit: 6, memory: true, memory_problem: null, threads: 12, running: 0, profile: null, ...extra,
});
const BOTS: DeskBot[] = [
  face(HIDE, "Hide", null, "", null),
  face(MK, "마케팅", { animal: "fox", color: "slate" }, "영상, 공지, 블로그 글을 맡아요. 말투는 친근하게 쓰고, 공지는 세 줄 안쪽으로 줄여요. 숫자나 출시일은 지어내지 말고 Hide에게 물어봐요.", "영상, 공지, 블로그 글을 맡아요", { agent: "claude", model: "sonnet", effort: "medium", selection: { agent: "claude", model: "sonnet", effort: "medium" } }),
  face(DEV, "개발", { animal: "penguin", color: "teal" }, "코드, PR, 출시 점검을 맡아요.", "코드, PR, 출시 점검을 맡아요"),
];
const DESK: DeskSection = {
  selection: { agent: "claude", model: "opus", effort: "high" }, agents: AGENTS, settings: { enabled: true, location: "desk", threads_cap: null }, lane: { view_width: null, session_width: null }, bots: BOTS, bot_talk: true, thread_bots: 5, spoken_posts: false,
};

const me = (id: number, at_ms: number, text: string): DeskItem => ({ kind: "user", id, text, at_ms, mentions: [] });
const says = (id: number, at_ms: number, text: string, by?: string): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...(by ? { bot: by } : {}) });
const name = (id: string) => BOTS.find((one) => one.id === id)!.name;
const call = (id: number, at_ms: number, by: string, to: string, n: number, text: string): DeskItem => ({ kind: "user", id, text, at_ms, mentions: [], author: { kind: "bot", id: by, name: name(by) }, call: { to, n } });

/** One thread's row, started from message `item` of `bot`'s conversation. */
function row(number: number, bot: string, title: string, at: number, item: number | null, extra: Partial<DeskThreadRow> = {}): DeskThreadRow {
  return {
    number, bot, opener: { kind: "operator" }, ...(item !== null ? { origin: { conversation: TALK[bot]!, item, opened_by: "bot", asked_in: "conversation" } } : {}),
    at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: at, agent: "claude", title, text: title, text_cut: false, files: 0, attachments: [], preview: { kind: "text", text: extra.summary ?? title }, summary: null,
    replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [{ id: PROJECT.id, label: PROJECT.label, gone: false }], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at, ...extra,
  };
}

/** A side thread's messages and its first post. */
type Side = { head: { at: number; text: string; by: "operator" | string }; items: DeskItem[] };
type Drawn = { bot: string; talk: Record<string, DeskItem[]>; rows: DeskThreadRow[]; asks: DeskThreadAsk[]; /** The questions read and left. */ resting?: DeskThreadAsk[]; sides: Record<number, Side>; room: DeskRoomWindow; boxes: Record<string, DeskBox>; /** The bots of the devices this one opens. */ devices?: DeskDeviceBot[]; /** What each thread runs on, when not the scene's. */ runs?: { model: string; effort: string } };

const written = (text: string, mentions: DeskBox["draft"]["mentions"] = []): DeskBox => ({ ...EMPTY_BOX, draft: { text, mentions } });

function drawn(state: SceneState, now: number): Drawn {
  const at = (minutesAgo: number) => now - minutesAgo * MINUTE;
  const room = openBot(DESK_ROOM_CLOSED, HIDE);
  const release = [me(1, at(20), "다음 주 1.6 나가는 거 바뀐 점 정리해 줘."), says(2, at(19), "세 가지예요. 받아쓰기가 두 배 빨라졌고, 봇이 다른 봇을 부를 수 있고, 파일 탭 탐색기를 접을 수 있어요.")];
  const together = [me(1, at(20), "1.6 출시 준비 같이 해 줘. 공지는 마케팅이랑 맞추고."), says(2, at(18), "변경 내역은 제가 정리할게요. 공지 문구는 마케팅에게, 출시 전 점검은 개발에게 물어볼게요.")];
  const asks: DeskThreadAsk[] = [];
  if (isCalledScene(state)) {
    const { items, rows, devices, draft } = calledMoment(state, now, TALK[HIDE]!, (number, title, moved, extra) => row(number, HIDE, title, moved, null, extra));
    if (state === "called-asking") asks.push({ id: "desk:144:9", thread: 144, bot: HIDE, asker: MK, title: "공지 한 줄", since_unix_ms: at(7), ask: { kind: "bot", line: "누구 보라고 쓸까요?" }, menu: { replies: 0, unread: false, running: 0 } });
    return { bot: HIDE, talk: { [HIDE]: items }, rows, asks, sides: {}, room: enterBox(room, "centre"), boxes: draft ? { [botBox(HIDE)]: written(draft.text, draft.bots) } : {}, devices };
  }
  switch (state) {
    case "at-menu":
      return { bot: HIDE, talk: { [HIDE]: release }, rows: [row(143, HIDE, "1.6 변경 내역 정리", at(19), 2, { summary: "바뀐 점 세 가지를 정리했어요", unread: true, mark: "done" })], asks, sides: {}, room: enterBox(room, "centre"), boxes: { [botBox(HIDE)]: written("@") } };
    case "at-menu-many":
      return {
        bot: HIDE, talk: { [HIDE]: release }, asks, sides: {}, room: enterBox(room, "centre"), boxes: { [botBox(HIDE)]: written("@") },
        // 리서치 was called last, then 개발.
        rows: MANY_THREADS.map((title, i) => row(143 + i, HIDE, title, at(19 + (MANY_THREADS.length - i) * 37), 2, i === 16 ? { lead: "more0", participants: [{ bot: "more0", role: "lead", state: "done" }] } : i === 9 ? { lead: DEV, participants: [{ bot: DEV, role: "lead", state: "done" }] } : {})),
      };
    case "after-send": {
      const words = "@마케팅 이걸로 1.6 출시 공지 초안 두 가지 써 줘.";
      const sent = me(3, at(2), words);
      const notice = row(144, HIDE, "1.6 출시 공지 초안", at(2), 3, { lead: MK, participants: [{ bot: MK, role: "lead", state: "done" }], origin: { conversation: TALK[HIDE]!, item: 3, opened_by: "operator", asked_in: "conversation" }, unread: true, mark: "done", summary: "초안 두 가지가 왔어요" });
      return {
        bot: HIDE, talk: { [HIDE]: [...release, sent] }, rows: [notice], asks,
        sides: { 144: { head: { at: at(2), text: words, by: "operator" }, items: [says(2, at(1), "Hide 방에서 정리한 바뀐 점 세 가지로 두 가지 써 봤어요.\n\n1. 말하면 두 배 빨리 받아 적어요. 이제 봇이 다른 봇에게 일을 넘겨요.\n2. 1.6에서는 봇끼리 일을 주고받아요. 받아쓰기는 두 배 빨라졌고요.")] } },
        room: openThread(room, 144, HIDE), boxes: {},
      };
    }
    case "bot-calls-bot":
    case "count-used-up": {
      const changes = row(146, HIDE, "변경 내역 정리", at(18), 2, { state: "working", mark: "going", working_line: "PR 12개를 읽는 중" });
      const notice = row(147, HIDE, "공지 문구 맞추기", at(18), 2, {
        lead: MK, participants: [{ bot: MK, role: "lead", state: "done" }, { bot: HIDE, role: "caller", state: "done" }], replies: 4, mark: state === "bot-calls-bot" ? "done" : "quiet", unread: state === "bot-calls-bot",
        talk: { used: 3, total: 6, expect: "공지 문구 한 줄", ended: 7, starter: HIDE },
      });
      const out = state === "count-used-up";
      const check = row(148, HIDE, "출시 전 점검", at(18), 2, {
        lead: DEV, participants: [{ bot: DEV, role: "lead", state: out ? "asking" : "asking" }, { bot: HIDE, role: "caller", state: "done" }], replies: out ? 7 : 2, state: "asking", mark: "turn",
        talk: out ? { used: 6, total: 6, expect: "이번에 같이 내도 되는지", out: true, more: true, starter: HIDE, held: 3 } : { used: 2, total: 6, expect: "이번에 같이 내도 되는지", starter: HIDE },
      });
      asks.push({ id: "desk:148:9", thread: 148, bot: HIDE, title: "출시 전 점검", since_unix_ms: at(1), ask: { kind: "bot", line: out ? "윈도우 빌드를 이번에 같이 낼까요?" : "윈도우 서명 인증서를 갱신할까요?" }, menu: { replies: 0, unread: false, running: 0 }, ...(out ? { more: true } : {}) });
      const sides: Record<number, Side> = {
        147: {
          head: { at: at(18), text: "1.6 공지 문구를 한 줄로 맞춘다.", by: HIDE },
          items: [
            call(1, at(18), HIDE, MK, 1, "@마케팅 1.6 공지 문구 한 줄 써 줘. 바뀐 점은 받아쓰기 두 배, 봇끼리 부르기, 탐색기 접기예요."),
            says(2, at(17), "두 가지 써 봤어요. ① “봇이 봇을 부르고, 받아쓰기는 두 배 빨라졌어요.” ② “1.6, 봇끼리 일을 넘겨요.”"),
            call(3, at(17), MK, HIDE, 2, "@Hide 어느 쪽이 나아요?"),
            call(4, at(17), HIDE, MK, 3, "@마케팅 ①로 가되 조금 더 짧게요."),
            says(7, at(16), "확정했어요. “봇이 봇을 부르고, 받아쓰기는 두 배.”"),
          ],
        },
        148: {
          head: { at: at(18), text: "출시 전 점검을 한다.", by: HIDE },
          items: [
            call(1, at(12), DEV, HIDE, 5, "윈도우 서명 인증서가 사흘 뒤에 끝나요. 윈도우는 갱신한 뒤 다음 주에 따로 내는 게 안전해요. @Hide"),
            call(2, at(11), HIDE, DEV, 6, "공지에 윈도우가 들어가 있어서 같이 나가야 해요. 오늘 갱신할 수 있나요? @개발"),
            { kind: "user", id: 3, text: "갱신은 사람이 인증서 사이트에서 해야 해서, 오늘 되는지는 제가 알 수 없어요. @Hide", at_ms: at(10), mentions: [], author: { kind: "bot", id: DEV, name: name(DEV) } },
            { kind: "ask", id: 9, question: "윈도우 빌드를 이번에 같이 낼까요? 개발은 다음 주에 따로, Hide는 인증서를 갱신하고 같이 내자는 쪽이에요.", choices: ["다음 주에 따로 내기", "갱신하고 같이 내기"], session: null, at_ms: at(1), answer: null },
          ],
        },
      };
      const talk = [...together, says(8, at(1), "마케팅과 공지 문구를 정했어요. “봇이 봇을 부르고, 받아쓰기는 두 배.” 점검은 개발이 하나 물어본 게 있어요.")];
      return { bot: HIDE, talk: { [HIDE]: talk }, rows: out ? [notice, check] : [changes, notice, check], asks, sides, room: openThread(room, out ? 148 : 147, HIDE), boxes: {} };
    }
    case "device-call": {
      const talk = [me(1, at(4), "1.6 변경 내역 정리해 줘."), says(2, at(3), "정리했어요. 어젯밤 빌드 결과만 확인하면 돼요.")];
      const rows = [row(139, HIDE, "받아쓰기 속도 재기", at(60 * 24), null, { summary: "평균 0.8초에서 0.4초로" }), row(143, HIDE, "1.6 변경 내역 정리", at(2), null, { summary: "바뀐 점 세 가지를 정리했어요", unread: true, mark: "done" })];
      return { bot: HIDE, talk: { [HIDE]: talk }, rows, asks, sides: {}, room: enterBox(room, "centre"), boxes: { [botBox(HIDE)]: written("@") }, devices: [BUILD] };
    }
    case "device-answer":
    case "device-approval":
    case "device-approval-away":
    case "device-drop":
    case "device-lost":
    case "hide-lost":
    case "device-refused":
    case "device-guest":
    case "device-question": {
      const drop = state === "device-drop";
      const held = deviceMoment(state, now);
      const guest = state === "device-guest" || state === "device-question";
      const sent = me(3, held.at, held.said);
      const thread = row(held.number, HIDE, held.title, held.at, 3, { origin: { conversation: TALK[HIDE]!, item: 3, opened_by: "operator", asked_in: "conversation" }, ...held.row });
      const resting: DeskThreadAsk[] = [];
      if (held.ask) (held.read ? resting : asks).push({ ...held.ask, id: held.ask.id.replace("desk:0:", `desk:${held.number}:`), thread: held.number, bot: HIDE, title: held.title });
      return {
        bot: HIDE, talk: { [HIDE]: [me(1, at(guest ? 13 : 61), "1.6 변경 내역 정리해 줘."), says(2, at(guest ? 12 : 60), "정리했어요. 어젯밤 빌드 결과만 확인하면 돼요."), sent] }, rows: [thread], asks, resting,
        sides: { [held.number]: { head: { at: held.at, text: held.said, by: "operator" }, items: held.items } },
        room: drop ? enterBox(openThread(room, held.number, HIDE), "centre") : openThread(room, held.number, HIDE), boxes: drop ? { [botBox(HIDE)]: written("@") } : {},
        devices: held.row.device_bots, runs: { model: "sonnet", effort: "medium" },
      };
    }
    case "marketing-room":
    case "bot-settings": {
      const own = [
        me(1, at(60 * 24), "다음 영상은 봇 자동화로 가자. 예고편도 하나 만들어 줘."), says(2, at(60 * 24 - 1), "30초짜리로 만들게요."),
        me(3, at(30), "요즘 영상 댓글에서 제일 많이 나오는 말이 뭐야?"),
        says(4, at(29), "“봇끼리 일을 넘길 수 있나요?”가 제일 많아요. 마침 오늘 Hide 방에 불려 가서 1.6 공지 문구를 같이 맞췄어요. @thread(147 공지 문구 맞추기)"),
      ];
      const trailer = row(131, MK, "예고편 만들기", at(60 * 24 - 1), 2, { summary: "30초짜리 예고편을 만들었어요", replies: 4 });
      const mkRoom = openBot(DESK_ROOM_CLOSED, MK);
      return { bot: MK, talk: { [MK]: own }, rows: [trailer, row(147, HIDE, "공지 문구 맞추기", at(18), null, { lead: MK })], asks, sides: {}, room: state === "bot-settings" ? openSettings(mkRoom, { id: MK }) : mkRoom, boxes: {} };
    }
    case "at-in-thread":
    case "at-full": {
      const full = state === "at-full";
      const changes = row(146, HIDE, "변경 내역 정리", at(12), 2, { participants: [{ bot: HIDE, role: "lead", state: "done" }, { bot: MK, role: "guest", state: full ? "done" : "working" }, ...(full ? [DEV, "more0", "more1"].map((bot) => ({ bot, role: "guest" as const, state: "done" as const })) : [])], replies: 5, state: full ? "done" : "working", mark: full ? "quiet" : "going" });
      return {
        bot: HIDE, talk: { [HIDE]: [me(1, at(14), "1.6 변경 내역 정리해 줘."), says(2, at(12), "PR을 읽고 정리할게요.")] }, rows: [changes], asks,
        sides: {
          146: {
            head: { at: at(12), text: "1.6 변경 내역을 정리한다.", by: HIDE },
            items: [
              says(2, at(4), "정리했어요. ① 받아쓰기가 두 배 빨라짐 ② 봇이 다른 봇을 부름 ③ 파일 탭 탐색기 접기"),
              me(3, at(3), "@마케팅 이거 공지용으로 한 줄로 줄여 줘."),
              { kind: "notice", id: 30, notice: "guest_joined", agent: null, detail: MK },
              says(4, at(3), "“봇이 봇을 부르고, 받아쓰기는 두 배.” 어때요?", MK),
              me(5, at(2), "좋아. 이 문장 릴리스 노트 맨 위에도 넣어 줘."),
              says(6, at(2), "넣었어요. 릴리스 노트 맨 위에 한 줄 추가했어요."),
            ],
          },
        },
        room: enterBox(openThread(room, 146, HIDE), "side"), boxes: full ? { "thread:146": written("@고") } : {},
      };
    }
  }
}

function section(shown: Drawn, now: number): DeskThreadsSection {
  const rows = [...shown.rows].sort((a, b) => a.at_unix_ms - b.at_unix_ms || a.number - b.number);
  const asking = shown.asks.map((ask) => ask.thread);
  const counts = { asking: asking.length, reads: 0, active: 0 };
  const conversation = (bot: string) => (shown.talk[bot] ? { ...row(TALK[bot]!, bot, name(bot), now, null), source: "conversation" as const, projects: [] } : null);
  const listed = (bot: string) => rows.filter((one) => one.bot === bot).length;
  return {
    rows, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts, asking, active: [], reads: [], unread: false, asks: shown.asks, resting: shown.resting ?? [], unreadable: false,
    bots: BOTS.map((bot) => ({
      bot: bot.id, rows_rev: 1, conversation: conversation(bot.id), desk: TALK[bot.id]!, outside_unread: false, unread: false, turn: asking.length > 0 && bot.id === HIDE, counts, more: false,
      parts: listed(bot.id) ? [{ project: { id: PROJECT.id, label: PROJECT.label, gone: false }, start: true, threads: listed(bot.id), recent: [] }] : [], listed: listed(bot.id), opened: { room: listed(bot.id), automation: 0, outside: 0 }, outside: [],
    })), sources: [],
  };
}

function pageOf(shown: Drawn, number: number, current: DeskThreadsSection): DeskThreadPage | null {
  const frame = { model: shown.runs?.model ?? "opus", effort: shown.runs?.effort ?? "high", more: false, queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [] };
  const talkOf = Object.entries(TALK).find(([, talk]) => talk === number)?.[0];
  if (talkOf) {
    const conversation = current.bots?.find((one) => one.bot === talkOf)?.conversation;
    const [head, ...items] = shown.talk[talkOf] ?? [];
    if (!conversation || head?.kind !== "user") return null;
    return { profile: null, ...frame, row: conversation, agent: "claude", head: { item: head.id, text: head.text, mentions: [], attachments: [], at_unix_ms: head.at_ms, author: { kind: "operator" } }, items };
  }
  const side = shown.sides[number];
  const own = current.rows.find((one) => one.number === number);
  if (!side || !own) return null;
  const by = side.head.by;
  const author = by === "operator" ? { kind: "operator" as const } : { kind: "bot" as const, id: by, name: name(by) };
  const origin = own.origin;
  const from = origin ? shown.talk[own.bot ?? HIDE]?.find((one) => one.id === origin.item) : undefined;
  return {
    ...frame, row: own, agent: "claude", items: side.items,
    // A thread opened from a message of the room starts from it: its head is that message, which the quote draws.
    head: { item: 100, text: side.head.text, mentions: [], attachments: [], at_unix_ms: side.head.at, author, ...(own.origin?.opened_by === "operator" ? { is_start: true } : {}) },
    profile: null, ...(from && (from.kind === "reply" || from.kind === "user") ? { start: { item: from.id, text: from.text, mentions: [], attachments: [], at_unix_ms: from.at_ms, author: from.kind === "reply" ? { kind: "bot" as const, id: own.bot ?? HIDE, name: name(own.bot ?? HIDE) } : { kind: "operator" as const }, agent: from.kind === "reply" ? from.agent : null } } : {}),
  };
}

export function BotToBotScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "dark" ? "dark" : "light";
  const state = (params.get("state") ?? "at-menu") as SceneState;
  if (!BOT_TO_BOT_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown bot-to-bot scene ${state}`);
  const now = useMemo(() => Date.now(), []);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    const shown = drawn(state, now);
    const crowded = state === "at-menu-many";
    const manyBots = crowded || state === "at-full";
    const current = section(shown, now);
    configureDeskThreadCalls((event) => {
      const { request_id, call } = (event as unknown as { payload: { request_id: string; call: DeskThreadCall } }).payload;
      const page = "read" in call && "thread" in call.read ? pageOf(shown, call.read.thread, current) : null;
      queueMicrotask(() => receiveDeskThreadResult(page ? { request_id, ok: true, value: page } : { request_id, ok: false, code: "thread_not_found" }));
      return true;
    });
    useShellStore.setState({
      connection: "live", agents: [], desk: manyBots ? { ...DESK, bots: [...BOTS, ...MORE_BOTS.map(([label, role, animal, color], i) => face(`more${i}`, label, { animal, color }, role, role))] } : shown.devices ? { ...DESK, bots: BOTS.slice(0, 2), device_bots: shown.devices } : DESK, deskThreads: current, deskLive: { threads: {} },
      deskMentions: {
        sessions: crowded ? MANY_SESSIONS.map((label, i) => ({ id: `s${i}`, name: label, agent_kind: i % 3 === 1 ? "codex" : "claude", mark: i === 1 ? "turn" : i < 5 ? "going" : "quiet", detail: null, parent: null, project: MANY_PROJECTS[i % 4]!, branch: "main", last_prompt_at_unix_ms: now - (i + 1) * 9 * MINUTE })) : [],
        projects: crowded ? MANY_PROJECTS.map((label, i) => ({ id: `p${i}`, name: label, sessions: Array.from({ length: i % 4 }, (_, n) => `x${n}`) })) : [{ id: PROJECT.id, name: PROJECT.label, sessions: [] }],
        threads: [...shown.rows].reverse().filter((one) => one.bot === HIDE).map((one) => ({ number: one.number, bot: HIDE, title: one.title, text: one.text, state: one.state })) },
      deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } },
      rest: {
        ui_state: { interface_language: "ko", agent_logo_mode: "shown" },
        navigator: { siblings_shown: 3, devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac", agent_scope: { raised: [], desk_asks: [] } }], workspaces: [{ id: PROJECT.id, label: PROJECT.label, path: PROJECT.path, device_id: "local", registered: true, temporary: false, checkouts: [] }] },
        missions: { items: [] },
      },
      pairing: NOTHING_UNDER_WAY, usage: { nodes: [] }, automations: { items: [] },
    } as never);
    useUiStore.setState({ screen: { kind: "desk" }, overviewOpen: false, deskRoom: shown.room, deskBoxes: shown.boxes });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    return () => {
      configureDeskThreadCalls(null);
    };
  }, [state, theme, now]);
  return (
    <TooltipProvider>
      <div className="flex h-screen min-h-0 bg-background text-foreground" data-bot-to-bot-scene={state}><DeskScreen actions={actions} /></div>
    </TooltipProvider>
  );
}
