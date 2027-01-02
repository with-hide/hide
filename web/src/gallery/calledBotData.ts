// A bot called with `@` in Hide's room answering there (Doop `부른 봇의 답`, 1 to 3), one moment each, for the desktop's room
// (`BotToBotScene`) and the phone's (`MobilePhoneScene`), which draw the same conversation and rows at their sizes.

import type { DeskItem } from "../desk";
import type { DeskDeviceBot, DeskThreadRow } from "../snapshot";
import { BUILD } from "./deviceBotData";

export const CALLED_SCENES = [
  { state: "called-answer", label: "Called · 마케팅's answer in Hide's room under its own face, its thread's line under it, and Hide going on from it" },
  { state: "called-working", label: "Called · 마케팅 writing: its message where the answer will stand, saying what it does, over its thread's line" },
  { state: "called-long", label: "Called · 개발's long answer: its first lines and `더 보기`" },
  { state: "called-later", label: "Called · After more was said in the thread: the answer as it was, the line with the newer reply" },
  { state: "called-late", label: "Called · An answer that came after other talk: last, over it my words that it answers" },
  { state: "called-result", label: "Called · Long work: the first answer, then the finished result with one line under the newest" },
  { state: "called-asking", label: "Called · 마케팅 asks before it answers, and 개발's turn failed: each says so in its message" },
  { state: "called-device", label: "Called · The Mac mini's 빌드, its device beside its name" },
  { state: "called-sharing", label: "Called · @마케팅 @개발 together: Hide hands the work out and says who works with it" },
  { state: "called-shared", label: "Called · Hide's one answer for the two it called, the line saying whom it was with" },
  { state: "called-naming", label: "Called · Two bots named in the box, which says who takes the message before it goes" },
] as const;

export type CalledScene = (typeof CALLED_SCENES)[number]["state"];

export function isCalledScene(state: string): state is CalledScene {
  return CALLED_SCENES.some((scene) => scene.state === state);
}

const MINUTE = 60_000;
const HIDE = "hide";
const MK = "marketing";
const DEV = "dev";

export type CalledMoment = { items: DeskItem[]; rows: DeskThreadRow[]; devices?: DeskDeviceBot[]; /** The words in the room's box, and the bots they name. */ draft?: { text: string; bots: { kind: "bot"; id: string; name: string }[] } };

/** What Hide's room `conversation` holds at `state`; `row` makes a thread's row as the scene's other rows are made. */
export function calledMoment(state: CalledScene, now: number, conversation: number, row: (number: number, title: string, at: number, extra: Partial<DeskThreadRow>) => DeskThreadRow): CalledMoment {
  const at = (minutes: number) => now - minutes * MINUTE;
  const me = (id: number, minutes: number, text: string): DeskItem => ({ kind: "user", id, text, at_ms: at(minutes), mentions: [] });
  const says = (id: number, minutes: number, text: string, called?: { bot: string; thread: number }): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: at(minutes), state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...(called ? { bot: called.bot, automation_threads: [called.thread] } : {}) });
  const thread = (number: number, bot: string, title: string, asked: { item: number; text: string; minutes: number }, minutes: number, extra: Partial<DeskThreadRow>) => row(number, title, at(minutes), {
    at_unix_ms: at(asked.minutes), text: asked.text, lead: bot, participants: [{ bot, role: "lead", state: extra.state ?? "done" }], origin: { conversation, item: asked.item, opened_by: "operator", asked_in: "conversation" }, ...extra,
  });
  const answered = (...items: number[]) => ({ answers: items.map((item) => ({ item, reply: item + 100 })), current: true });
  const writing = { state: "thinking", mark: "going", replies: 0, preview: null, in_room: {} } as const;
  switch (state) {
    case "called-answer": {
      const text = "@마케팅 이걸로 공지 초안 두 가지 써 줘";
      return {
        items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요. 받아쓰기가 두 배 빨라졌고, 봇이 다른 봇을 부를 수 있고, 파일 탐색기를 접을 수 있어요."), me(3, 15, text), says(4, 14, "두 가지 써 봤어요.  \n① 말하면 두 배 빨리 받아 적어요. 이제 봇이 다른 봇에게 일을 넘겨요.  \n② 1.6에서는 봇끼리 일을 주고받아요. 받아쓰기는 두 배 빨라졌고요.", { bot: MK, thread: 144 }), me(5, 12, "첫 번째로 가자. 배포 문구에도 넣어 줘"), says(6, 11, "①을 배포 문구에 넣었어요.")],
        rows: [thread(144, MK, "1.6 출시 공지 초안", { item: 3, text, minutes: 15 }, 14, { in_room: answered(4) })],
      };
    }
    case "called-working": {
      const text = "@마케팅 공지 초안 두 가지 써 줘";
      return { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 1, text)], rows: [thread(144, MK, "공지 초안", { item: 3, text, minutes: 1 }, 1, { ...writing, working_line: "초안을 쓰는 중" })] };
    }
    case "called-long": {
      const text = "@개발 출시 전에 볼 것 점검해 줘";
      const points = ["윈도우 서명 인증서가 다음 달에 끝나요.", "폰 앱은 심사에 하루쯤 더 걸려서 먼저 올려야 해요.", "맥 앱은 공증까지 끝났어요.", "이전 판에서 올라오는 설정은 그대로 읽혀요.", "받아쓰기 모델은 처음 쓸 때 내려받아요.", "릴리스 노트는 네 언어로 준비됐어요."];
      return { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 6, text), says(4, 5, `출시해도 돼요. 볼 것은 두 가지예요.\n\n${points.map((point, index) => `${index + 1}. ${point}`).join("\n")}`, { bot: DEV, thread: 145 })], rows: [thread(145, DEV, "출시 전 점검", { item: 3, text, minutes: 6 }, 5, { in_room: answered(4) })] };
    }
    case "called-later": {
      const text = "@마케팅 공지 초안 한 줄 써 줘";
      return { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 9, text), says(4, 8, "“봇이 봇을 부르고, 받아쓰기는 두 배 빨라졌어요.”", { bot: MK, thread: 144 })], rows: [thread(144, MK, "공지 한 줄", { item: 3, text, minutes: 9 }, 0, { in_room: { answers: [{ item: 4, reply: 104 }] }, replies: 5, unread: true, mark: "done", summary: "더 짧게 고쳤어요" })] };
    }
    case "called-late": {
      const text = "@마케팅 공지 초안 한 줄 써 줘";
      return { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 9, text), me(5, 8, "그동안 오늘 일정 알려 줘"), says(6, 7, "3시에 회의가 하나 있어요."), says(7, 2, "“봇이 봇을 부르고, 받아쓰기는 두 배.”", { bot: MK, thread: 144 })], rows: [thread(144, MK, "공지 한 줄", { item: 3, text, minutes: 9 }, 2, { in_room: answered(7) })] };
    }
    case "called-result": {
      const text = "@개발 로그인 버그 고쳐 줘";
      return { items: [me(1, 90, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 89, "세 가지예요."), me(3, 70, text), says(4, 69, "원인을 찾아 고칠게요. 합쳐지면 알려 드릴게요.", { bot: DEV, thread: 145 }), says(5, 2, "고쳐서 합쳤어요. 로그인 창이 두 번 뜨던 문제였어요.", { bot: DEV, thread: 145 })], rows: [thread(145, DEV, "로그인 버그", { item: 3, text, minutes: 70 }, 2, { in_room: answered(4, 5), replies: 6 })] };
    }
    case "called-asking": {
      const text = "@마케팅 공지 초안 한 줄 써 줘";
      const failed = "@개발 출시 전에 볼 것 점검해 줘";
      return {
        items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 9, text), me(4, 8, failed)],
        rows: [thread(144, MK, "공지 한 줄", { item: 3, text, minutes: 9 }, 7, { ...writing, state: "asking", mark: "turn" }), thread(145, DEV, "출시 전 점검", { item: 4, text: failed, minutes: 8 }, 6, { ...writing, state: "stopped", mark: "quiet" })],
      };
    }
    case "called-sharing":
    case "called-shared": {
      const text = "@마케팅 @개발 1.6 준비 어때?";
      const over = state === "called-shared";
      const guest = (bot: string) => ({ bot, role: "guest" as const, state: over ? ("done" as const) : ("thinking" as const) });
      const participants = [{ bot: HIDE, role: "lead" as const, state: "done" as const }, guest(MK), guest(DEV)];
      const asked = { item: 3, text, minutes: 9 };
      const shared = { lead: undefined, participants, replies: over ? 4 : 1 };
      return over
        ? { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 9, text), says(4, 5, "내보낼 수 있어요. 공지는 다 됐고, 윈도우 서명 인증서만 이번 주에 바꾸면 돼요.", { bot: HIDE, thread: 146 })], rows: [thread(146, HIDE, "1.6 준비", asked, 5, { ...shared, talk: { used: 2, total: 6, starter: HIDE, ended: 104 }, in_room: answered(4) })] }
        : { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 9, text)], rows: [thread(146, HIDE, "1.6 준비", asked, 8, { ...writing, ...shared, answering: true, talk: { used: 2, total: 6, starter: HIDE } })] };
    }
    case "called-naming":
      return { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요.")], rows: [], draft: { text: "@마케팅 @개발 1.6 준비 어때?", bots: [{ kind: "bot", id: MK, name: "마케팅" }, { kind: "bot", id: DEV, name: "개발" }] } };
    case "called-device": {
      const text = "@빌드 어젯밤 빌드 결과 알려 줘";
      return { items: [me(1, 20, "다음 주 1.6에서 바뀐 점 정리해 줘"), says(2, 19, "세 가지예요."), me(3, 6, text), says(4, 5, "두 번 다 통과했어요. 걸린 시간은 21분이에요.", { bot: BUILD.id, thread: 146 })], rows: [thread(146, BUILD.id, "어젯밤 빌드 결과", { item: 3, text, minutes: 6 }, 5, { in_room: answered(4), device_bots: [BUILD] })], devices: [BUILD] };
    }
  }
}
