// Flow 14: many Hide Bots (PRD Hide Bot 2). The learner makes a second bot
// from the sidebar's bot section, by its name, and its room opens: its own
// posts, its own box. A post there is that bot's thread, which its agent
// answers a few seconds later, starting a session (staged: no agent runs on a
// practice screen, `../worlds/hide-bots.ts`). Closing the thread shows the
// room's 개요, where the bot's session and the file it opened are gathered.

import { chapter } from "../chapter";
import { HIDE_BOTS_WORLD, MADE_BOT, made, posted, replied, type HideBotsModel } from "../worlds/hide-bots";

const ADD = "[data-sidebar-bots-add]";
const NAME = "[data-bot-settings-name]";
const BOX = "[data-desk-composer-input]";

export default chapter<HideBotsModel>({
  id: "hide-bots",
  number: 14,
  version: 1,
  since: "1.4.0",
  world: HIDE_BOTS_WORLD,
  quest: true,
  preview: "rows",
  steps: [
    // The bots live in the sidebar, under the tool rows.
    { id: "section", target: "[data-sidebar-bots]", side: "right", scene: 1500 },
    { id: "add", quest: true, target: ADD, side: "right", gesture: { click: true }, shown: "[data-bot-settings]" },
    // Its name gives it its animal until one is picked; Esc closed the window, ⏎ opens it again.
    { id: "name", target: NAME, side: "bottom", gesture: { type: { input: NAME, text: "Release", open: ADD } } },
    { id: "make", quest: true, target: "[data-bot-settings-save]", side: "left", gesture: { click: true }, done: made },
    // The made bot's room came forward: its tile is chosen and its head names it.
    { id: "room", target: `[data-sidebar-bot="${MADE_BOT}"], [data-desk-chat-head]`, side: "right" },
    // The room's tile brings the box back when the room was left.
    { id: "write", target: BOX, side: "inside", gesture: { type: { input: BOX, text: "What is left before the release?", open: `[data-sidebar-bot="${MADE_BOT}"]` } } },
    { id: "post", quest: true, target: "[data-desk-composer-send]", side: "left", gesture: { click: true }, done: posted },
    // Its agent thinks about it and answers a few seconds later, starting a session.
    { id: "reply", target: "[data-hide-bot-thread]", side: "left", wait: true, done: replied },
    // Closing the thread shows 개요: the bot's week, projects, automations and the files its sessions opened.
    { id: "glance", quest: true, target: "[data-desk-thread-close]", side: "left", gesture: { click: true }, shown: "[data-desk-glance]" },
  ],
});
