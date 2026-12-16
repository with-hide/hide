// Flow 14: handing work to a Hide Bot (PRD Hide Bot 2), the chapter the What's
// new window's Hide Bot card opens. It starts in the room of 투자, a bot that
// already exists, in its conversation so far. The learner asks for this
// week's watchlist news and sends it; a few seconds
// later the bot's agent answers and opens a thread for the work, a line under
// its answer (staged: no agent runs on a practice screen,
// `../worlds/hide-bots.ts`). A press on the line opens the thread at the
// right, where a session gathers the news; closing it shows
// the room's 개요, where that session and its report file are gathered.
// Making a bot is left out: it is a press the learner finds alone.

import { chapter } from "../chapter";
import { HIDE_BOTS_WORLD, INVEST, posted, replied, type HideBotsModel } from "../worlds/hide-bots";

const BOX = "[data-desk-composer-input]";

export default chapter<HideBotsModel>({
  id: "hide-bots",
  number: 14,
  version: 3,
  since: "1.4.0",
  world: HIDE_BOTS_WORLD,
  quest: true,
  preview: "rows",
  steps: [
    // The room is seen first; the bot's tile brings the box back when the room was left.
    { id: "write", target: BOX, side: "inside", scene: 1500, gesture: { type: { input: BOX, words: "practice.hide-bots.world.request", open: `[data-sidebar-bot="${INVEST}"]` } } },
    { id: "post", quest: true, target: "[data-desk-composer-send]", side: "left", gesture: { click: true }, done: posted },
    // Its agent thinks about it and answers a few seconds later, opening a thread for the work.
    { id: "reply", target: "[data-desk-line]", side: "bottom", wait: true, done: replied },
    { id: "open", quest: true, target: "[data-desk-line-open]", side: "bottom", gesture: { click: true }, shown: "[data-hide-bot-thread]" },
    // Closing the thread shows 개요, the session and the report it opened gathered there; a window too narrow for both folds it to its button.
    { id: "glance", quest: true, target: "[data-desk-thread-close]", side: "left", gesture: { click: true }, shown: "[data-desk-glance-file], [data-desk-glance-unfold]" },
  ],
});
