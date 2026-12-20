// Flow 13, the second of the bot section (스레드): a bot's threads (ADR 0066, The room conversation; room.md, A
// thread's line and Opening a thread from a message), on the default bot,
// Hide, with everyday asks (operator 2026-12-20). It starts in Hide's room,
// where Hide answered a long ask, a four-day Jeju trip it writes up, by
// opening a thread for it, so the conversation keeps one line for that work.
// The learner opens that thread at the right, then opens threads of their own
// to carry a talk on: from Hide's answer with the message's 스레드 열기, which
// knows the conversation up to that message, sending it its first words (only
// the lodging); from a message of their own the same way; and with ⌘↵ from
// the conversation's box, which sends the words straight into a new thread
// under them (`../worlds/bot-threads.ts`; no agent runs on a practice screen).

import { chapter } from "../chapter";
import { BOT_THREADS_WORLD, fromAnswer, ITEM, sentApart, type BotThreadsModel } from "../worlds/bot-threads";

/** A message's 스레드 열기, in its hover tools over the message. */
const startTool = (item: number) => `[data-scroll-anchor="${item}"] [data-desk-post-tool="start"]`;
/** The box of the new thread standing at the right, and the conversation's own box. */
const START_BOX = "[data-hide-bot-start] [data-desk-composer-input]";
const TALK_BOX = "[data-desk-chat-column] [data-desk-composer-input]";

export default chapter<BotThreadsModel>({
  id: "bot-threads",
  number: 13,
  section: "bots",
  version: 1,
  since: "1.5.1",
  world: BOT_THREADS_WORLD,
  quest: true,
  preview: "rows",
  steps: [
    // The room is seen first: Hide opened a thread for the long work, and the conversation keeps its one line.
    { id: "line", target: "[data-desk-line]", side: "bottom", scene: 1500 },
    { id: "open", quest: true, target: "[data-desk-line-open]", side: "bottom", gesture: { click: true }, shown: "[data-hide-bot-thread]" },
    // Hide's answer carries on in a thread that knows the conversation up to it.
    { id: "answer", quest: true, target: startTool(ITEM.opens), side: "right", gesture: { click: true }, shown: `[data-hide-bot-start="${ITEM.opens}"]` },
    { id: "write", target: START_BOX, side: "left", gesture: { type: { input: START_BOX, words: "practice.bot-threads.world.followUp", open: startTool(ITEM.opens) } } },
    { id: "send", quest: true, target: "[data-hide-bot-start] [data-desk-composer-send]", side: "left", gesture: { click: true }, done: fromAnswer },
    // A message of the learner's own opens one the same way.
    { id: "mine", quest: true, target: startTool(ITEM.earlier), side: "right", gesture: { click: true }, shown: `[data-hide-bot-start="${ITEM.earlier}"]` },
    // ⌘↵ sends the box's words straight into a new thread, its line under them, and the box stays in the conversation.
    { id: "apart", quest: true, target: TALK_BOX, side: "right", gesture: { fieldKey: { input: TALK_BOX, key: "Enter", words: "practice.bot-threads.world.apart" } }, done: sentApart },
  ],
});
