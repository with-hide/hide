// Flow 14: handing work to a Hide Bot (PRD Hide Bot 2), the chapter the What's
// new window's Hide Bot card opens. It starts in the room of 투자, a bot that
// already exists, where this morning's automation post and its answer stand.
// The learner asks for this week's watchlist news and sends it; a few seconds
// later the bot's agent answers and starts a session (staged: no agent runs
// on a practice screen, `../worlds/hide-bots.ts`); closing the thread shows
// the room's 개요, where that session and its report file are gathered.
// Making a bot is left out: it is a press the learner finds alone.

import { chapter } from "../chapter";
import { HIDE_BOTS_WORLD, INVEST, posted, replied, type HideBotsModel } from "../worlds/hide-bots";

const BOX = "[data-desk-composer-input]";

export default chapter<HideBotsModel>({
  id: "hide-bots",
  number: 14,
  version: 2,
  since: "1.4.0",
  world: HIDE_BOTS_WORLD,
  quest: true,
  preview: "rows",
  steps: [
    // The room is seen first; the bot's tile brings the box back when the room was left.
    { id: "write", target: BOX, side: "inside", scene: 1500, gesture: { type: { input: BOX, words: "practice.hide-bots.world.request", open: `[data-sidebar-bot="${INVEST}"]` } } },
    { id: "post", quest: true, target: "[data-desk-composer-send]", side: "left", gesture: { click: true }, done: posted },
    // Its agent thinks about it and answers a few seconds later, starting a session.
    { id: "reply", target: "[data-hide-bot-thread]", side: "left", wait: true, done: replied },
    // Closing the thread shows 개요: the session and the report it opened, gathered.
    { id: "glance", quest: true, target: "[data-desk-thread-close]", side: "left", gesture: { click: true }, shown: "[data-desk-glance-file]" },
  ],
});
