// The bots the gallery's Hide Bot scenes draw (PRD Hide Bot 2, drawings ① and ⑥): Hide first, a bot with an
// unread reply, one whose thread asks the operator, and bots whose names fold to two lines.

import type { BotTile } from "../components/sidebar-bots";
import type { DeskBot } from "../snapshot";

const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6, ...part };
}

export const SCENE_BOTS: DeskBot[] = [
  bot("hide", "Hide", { default: true, threads: 12 }),
  bot("b1", "리뷰", { look: { animal: "otter", color: "coral" }, look_picked: true, threads: 5 }),
  bot("b2", "배포 점검", { look: { animal: "penguin", color: "teal" }, look_picked: true, threads: 14, running: 2, project: { id: "ws-shop", name: "shop-app", gone: false }, words: "배포 전에는 서명과 공증을 먼저 보고, 결과는 세 줄로 알려 줘." }),
  bot("b3", "고객 문의 정리", { look: { animal: "rabbit", color: "lavender" }, look_picked: true, threads: 3 }),
  bot("b4", "Weekly Release Notes", { look: { animal: "frog", color: "mustard" }, look_picked: true, threads: 2 }),
  bot("b5", "아침 정리", { look: { animal: "cat", color: "mustard" }, look_picked: true }),
  bot("b6", "PR 정리", { look: { animal: "fox", color: "charcoal" }, look_picked: true }),
];

export const SCENE_TILES: BotTile[] = SCENE_BOTS.map((one) => ({ bot: one, unread: one.id === "b1", turn: one.id === "b2", working: ["b1", "b2", "b3"].includes(one.id) }));
