// The Mac mini's 빌드 bot as the core names it here (PRD bot-other-device; Doop page `다른 기기 봇과 대화 (12-21)`, frames 1-5),
// for the desktop's scenes and the phone's: the same bot, the same words, the same five moments.

import { CLAUDE_OPTIONS } from "./deskSceneData";
import type { DeskDeviceBot, DeskItem, DeskThreadAsk, DeskThreadRow } from "../snapshot";

export const MINI = "mini";
export const BUILD_BOT = `core:${MINI}:bot:b2`;
export const BUILD: DeskDeviceBot = { id: BUILD_BOT, device_id: MINI, device: "맥미니", name: "빌드", look: { animal: "penguin", color: "teal" }, role: "밤마다 빌드하고 원인을 찾아요" };
export const BUILD_AWAY: DeskDeviceBot = { ...BUILD, unreachable: "not_connected" };

/** The five moments, in the frames' order; `hide-lost` is `device-lost` of this computer's own bot, `device-guest` is 빌드 brought into a thread Hide leads, its card there, and `device-question` its question there, read and not answered. */
export const DEVICE_BOT_MOMENTS = ["device-call", "device-answer", "device-approval", "device-approval-away", "device-drop", "device-lost", "hide-lost", "device-refused", "device-guest", "device-question"] as const;
export type DeviceBotMoment = (typeof DEVICE_BOT_MOMENTS)[number];

const MINUTE = 60_000;

/** The parts of its row a moment says, which the desktop's row and the phone's both carry. */
export type MomentRow = Partial<Pick<DeskThreadRow, "lead" | "participants" | "device_bots" | "reconnecting" | "state" | "mark" | "unread" | "replies" | "summary">>;

/** What the thread 빌드 answers in holds at `moment`: its row's own parts, its items after the first post, and its line of 내 차례, `read` once the person read it and left it. */
export function deviceMoment(moment: Exclude<DeviceBotMoment, "device-call">, now: number): { number: number; title: string; said: string; at: number; row: MomentRow; items: DeskItem[]; ask: Omit<DeskThreadAsk, "thread" | "bot" | "title"> | null; read?: true } {
  const at = (minutes: number) => now - minutes * MINUTE;
  const says = (id: number, minutes: number, text: string, bot = BUILD_BOT): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: at(minutes), state: "done", thought_ms: null, mentions: [], missions: [], bot, steps: {} });
  const mine = (id: number, minutes: number, text: string): DeskItem => ({ kind: "user", id, text, at_ms: at(minutes), mentions: [] });
  const led = (state: DeskThreadRow["state"], bot = BUILD): MomentRow => ({ lead: BUILD_BOT, participants: [{ bot: BUILD_BOT, role: "lead", state }], device_bots: [bot], state });
  const failed = { number: 151, title: "어젯밤 빌드 실패", said: "@빌드 어젯밤 빌드 왜 실패했어?" };
  const again = { number: 152, title: "1.6 빌드 다시 돌리기", said: "@빌드 1.6 빌드 다시 돌려 줘." };
  const card: DeskItem = { kind: "approval", id: 9, card: "command", command: "rm -rf ~/nightly/build-12-1[0-5]", folder: "~/nightly", reason: null, options: CLAUDE_OPTIONS, state: "waiting", chosen: null, refusal: null, bot: BUILD_BOT };
  const ask = (item: number, of: DeskThreadAsk["ask"], minutes: number): Omit<DeskThreadAsk, "thread" | "bot" | "title"> => ({ id: `desk:0:${item}`, since_unix_ms: at(minutes), menu: { replies: 0, unread: false, running: 0 }, ask: of, asker: BUILD_BOT, device_bot: BUILD });
  switch (moment) {
    case "device-answer":
      return { ...failed, at: at(3), ask: null, row: { ...led("done"), mark: "done", unread: true, replies: 1, summary: "디스크가 꽉 차서 멈췄어요" }, items: [says(2, 2, "맥미니의 디스크가 꽉 차서 02:14에 멈췄어요. 코드 문제는 아니에요. 지난 빌드 폴더 6개가 41GB를 쓰고 있어요. 지우고 다시 돌릴까요?")] };
    case "device-approval":
    case "device-approval-away": {
      const away = moment === "device-approval-away";
      const bot = away ? BUILD_AWAY : BUILD;
      return {
        ...failed, at: at(5), ask: { ...ask(9, { kind: "approval", card: "command" }, 1), device_bot: bot },
        row: { ...led("asking", bot), mark: "turn", replies: 3, ...(away ? { reconnecting: { device_id: MINI, device: "맥미니" } } : {}) },
        items: [says(2, 4, "지난 빌드 폴더 6개가 41GB를 쓰고 있어요. 지우고 다시 돌릴까요?"), mine(3, 3, "응, 지우고 다시 돌려 줘"), says(4, 2, "네, 먼저 오래된 폴더부터 지울게요."), card],
      };
    }
    case "device-drop":
      return { ...again, at: at(3), ask: null, row: { ...led("thinking", BUILD_AWAY), mark: "waiting", replies: 1, summary: "시작했어요", reconnecting: { device_id: MINI, device: "맥미니" } }, items: [says(2, 2, "시작했어요. 20분쯤 걸려요.")] };
    case "device-lost":
      return {
        ...again, at: at(33), ask: { ...ask(9, { kind: "bot", line: "빌드: 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?" }, 1), lost: { at_unix_ms: at(1) } }, row: { ...led("asking"), mark: "turn", replies: 1 },
        items: [says(2, 32, "시작했어요. 20분쯤 걸려요."), { kind: "ask", id: 9, question: "빌드: 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?", choices: ["이어서 시키기", "그만하기"], session: null, at_ms: at(1), answer: null, bot: BUILD_BOT, lost: { at_unix_ms: at(1) } }],
      };
    case "hide-lost": {
      const question = "Hide: 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?";
      const lost = { at_unix_ms: at(1) };
      return {
        number: 155, title: "배포 스크립트 고치기", said: "배포 스크립트 고쳐 줘.", at: at(33), ask: { id: "desk:0:9", since_unix_ms: at(1), menu: { replies: 0, unread: false, running: 0 }, ask: { kind: "bot", line: question }, lost }, row: { state: "asking", mark: "turn", replies: 0 },
        items: [{ kind: "ask", id: 9, question, choices: ["이어서 시키기", "그만하기"], session: null, at_ms: at(1), answer: null, lost }],
      };
    }
    case "device-refused":
      return { ...again, at: at(3), ask: null, row: { ...led("done", { ...BUILD, unreachable: "update_needed" }), mark: "quiet", replies: 1, summary: "시작했어요" }, items: [says(2, 2, "시작했어요. 20분쯤 걸려요."), mine(3, 1, "끝나면 크기도 알려 줘"), { kind: "notice", id: 4, notice: "bot_refused", agent: null, detail: "update_needed", bot: BUILD_BOT }] };
    case "device-guest":
      return {
        number: 153, title: "1.6 출시 점검", said: "1.6 출시 점검해 줘.", at: at(8), ask: ask(9, { kind: "approval", card: "command" }, 1),
        row: { participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: BUILD_BOT, role: "guest", state: "asking" }], device_bots: [BUILD], state: "asking", mark: "turn", replies: 2 },
        items: [{ kind: "reply", id: 2, agent: "claude", text: "변경 내역과 서명은 끝났어요. 밤 빌드만 확인하면 돼요.", at_ms: at(6), state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }, mine(3, 4, "@빌드 어젯밤 것 크기 재 줘."), { kind: "notice", id: 4, notice: "guest_joined", agent: null, detail: BUILD_BOT }, says(5, 3, "재 볼게요."), { ...card, command: "du -sh ~/nightly/build-12-20" }],
      };
    case "device-question":
      return {
        number: 154, title: "1.6 출시 점검", said: "1.6 출시 점검해 줘.", at: at(8), ask: ask(6, { kind: "bot", line: "지난 빌드 기록도 지울까요?" }, 1), read: true,
        row: { participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: BUILD_BOT, role: "guest", state: "done" }], device_bots: [BUILD], state: "done", mark: "quiet", replies: 2, summary: "변경 내역과 서명은 끝났어요" },
        items: [{ kind: "reply", id: 2, agent: "claude", text: "변경 내역과 서명은 끝났어요. 밤 빌드만 확인하면 돼요.", at_ms: at(6), state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }, mine(3, 4, "@빌드 오래된 빌드 치워 줘."), { kind: "notice", id: 4, notice: "guest_joined", agent: null, detail: BUILD_BOT }, says(5, 3, "빌드 폴더는 치웠어요."), { kind: "ask", id: 6, question: "지난 빌드 기록도 지울까요?", choices: ["지워 줘", "그냥 둬"], session: null, at_ms: at(1), answer: null, bot: BUILD_BOT }],
      };
  }
}
