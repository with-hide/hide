// Handing a bot what comes round every day (the chapter the first run's bot way
// and the What's new window's bot features open): in the room of Hide, the
// default bot, a daily job said in words and registered from its card, a call
// asked for tomorrow morning, the call ringing over the box, and the tab that
// lists what was handed over. Its world stages all of it (`../worlds/automation.ts`).

import { chapter } from "../chapter";
import { AUTOMATION_WORLD, BOT, called, callMade, dailyCard, MORNING, registered, type AutomationModel } from "../worlds/automation";

/** The room's own conversation, which a thread open at the right has a box and lines of its own beside. */
const TALK = "[data-desk-chat-drop]";
const BOX = `${TALK} [data-desk-composer-input]`;
/** What waits on the learner over the box, its question with its choices. */
const CHECK = `${TALK} [data-desk-check]`;
/** Words typed into the room's box and sent with its button; the bot's tile brings the box back when the room was left. */
const ask = (words: string) => ({ type: { input: BOX, words: `practice.automation.world.${words}`, open: `[data-sidebar-bot="${BOT}"]`, send: `${TALK} [data-desk-composer-send]` } });

export default chapter<AutomationModel>({
  id: "automation",
  number: 4,
  version: 6,
  // Version 5 also read a report, answered a question and waited on a fare, so a learner partway through starts over, and one who finished stays finished.
  resumeStep: () => 0,
  world: AUTOMATION_WORLD,
  steps: [
    // The room is seen first, on Hide telling what two of its automations found; then a job by the clock, answered with a card to check.
    { id: "daily", quest: true, target: BOX, scene: 1500, gesture: ask("dailyAsk"), done: dailyCard },
    { id: "register", quest: true, target: "[data-auto-draft-register]", about: "[data-auto-draft]", gesture: { click: true }, done: registered },
    // Said whole, the bot makes the call outright under its answer.
    { id: "call", quest: true, target: BOX, gesture: ask("callAsk"), done: callMade },
    // The practice skips to tomorrow 09:00 as the step comes up: the call rings over the box.
    { id: "morning", quest: true, target: `${TALK} [data-desk-check-act="choice-0"]`, about: CHECK, enter: { kind: MORNING, payload: {} }, gesture: { click: true }, done: called },
    { id: "glance", quest: true, target: '[data-room-panel-tab="automations"]', gesture: { click: true }, shown: '[data-room-panel-tab="automations"][data-state="active"]' },
  ],
});
