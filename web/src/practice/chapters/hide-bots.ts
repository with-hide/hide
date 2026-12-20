// Flow 12, the first of the bot section (봇 기본): a bot's room and its one
// lasting conversation. It starts in the room of Hide, the default bot, in its
// conversation so far: yesterday's everyday request, a trip to plan, the
// answer on Claude Code and the thread that answer opened. The learner reads the room (the
// conversation in the middle, a thread's line under an answer, the panel at
// the right), picks Codex in the box's agent bar, asks about yesterday's work
// and sends it; a few seconds later the conversation says `여기부터 Codex` and
// Codex answers from what was said with Claude, since Hide keeps the
// conversation and hands it over (staged: no agent runs on a practice screen,
// `../worlds/hide-bots.ts`). Threads are the next chapter's, so this one only
// glances at a line. Making a bot is left out: it is a press the learner finds alone.

import { chapter } from "../chapter";
import { HIDE_BOTS_WORLD, ROOM, posted, replied, SWITCH_TO, switched, type HideBotsModel } from "../worlds/hide-bots";

const BOX = "[data-desk-composer-input]";
const AGENT = '[data-desk-chat-column] [data-desk-bar="agent"]';

export default chapter<HideBotsModel>({
  id: "hide-bots",
  number: 12,
  section: "bots",
  version: 4,
  // Version 3's steps (write, post, reply, open, glance) taught a thread opened from an answer, which the threads
  // chapter teaches now; none has a counterpart here, so a learner partway through starts over, and one done stays done.
  resumeStep: () => 0,
  since: "1.5.1",
  world: HIDE_BOTS_WORLD,
  quest: true,
  preview: "rows",
  steps: [
    // The room is seen first: the bot's one lasting conversation in the middle.
    { id: "room", target: "[data-desk-chat-column]", side: "right", scene: 1500 },
    // Yesterday's answer opened a thread for the work; its line is all this chapter shows of threads.
    { id: "line", target: "[data-desk-line]", side: "bottom" },
    { id: "panel", target: "[data-room-panel-tabs]", side: "left" },
    // Another agent picked waits for the next message, which opens its session with the conversation handed over (mission-163).
    { id: "switch", quest: true, target: AGENT, side: "left", gesture: { pick: { at: AGENT, path: [`[data-desk-agent="${SWITCH_TO}"]`] } }, done: switched },
    // The bot's tile brings the box back when the room was left.
    { id: "write", target: BOX, side: "inside", gesture: { type: { input: BOX, words: "practice.hide-bots.world.request", open: `[data-sidebar-bot="${ROOM}"]` } } },
    { id: "post", quest: true, target: "[data-desk-composer-send]", side: "left", gesture: { click: true }, done: posted },
    // Codex's session opens with the conversation so far, and answers from the plan Claude made yesterday.
    { id: "handed", target: "[data-desk-chat-column]", side: "right", wait: true, done: replied },
  ],
});
