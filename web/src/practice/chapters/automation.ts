// Flow 6: a day with a bot as the learner's assistant (mission-169, round-3), the chapter the What's new window's 1.5.1
// automation highlight opens. It starts in the room of 개발, which already watches two things for the learner and opens
// by telling what they found; the learner opens one run's thread to see what it checked, then hands it three more jobs in
// words: a daily one, answered with a card to register (and one question the bot asks back), a wait on a pull request's
// CI and a call for tomorrow morning, each made outright under the bot's answer. The morning comes by itself (the
// practice skips the night): the call rings at the conversation's foot and `했어` ends it; the 자동화 tab then lists all
// of them, and the last card says what else to hand the bot (staged: no agent runs on a practice screen,
// `../worlds/automation.ts`).

import { chapter } from "../chapter";
import { AUTOMATION, AUTOMATION_WORLD, callMade, called, dailyCard, DEV, ITEM, MORNING, picked, registered, ringing, THREAD, waitMade, type AutomationModel } from "../worlds/automation";

/** The room's own conversation, which a thread open at the right has a box and lines of its own beside. */
const TALK = "[data-desk-chat-drop]";
const BOX = `${TALK} [data-desk-composer-input]`;
/** Words typed into the room's box and sent with its button; the bot's tile brings the box back when the room was left. */
const ask = (words: string) => ({ type: { input: BOX, words: `practice.automation.world.${words}`, open: `[data-sidebar-bot="${DEV}"]`, send: `${TALK} [data-desk-composer-send]` } });

export default chapter<AutomationModel>({
  id: "automation",
  number: 6,
  version: 4,
  since: "1.5.1",
  world: AUTOMATION_WORLD,
  quest: true,
  preview: "automation",
  steps: [
    // The room opens on the bot telling what its automations found, each run's thread line under its words.
    { id: "report", target: `${TALK} [data-scroll-anchor="${ITEM.told}"]`, side: "left", scene: 1500 },
    { id: "detail", quest: true, target: `${TALK} [data-scroll-anchor="${ITEM.told}"] [data-desk-line="${THREAD.errors}"] [data-desk-line-open]`, side: "left", gesture: { click: true }, shown: `[data-hide-bot-thread="${THREAD.errors}"]` },
    // A job by the clock: the bot answers with a card to check, then asks one thing back once it is registered.
    { id: "daily", quest: true, target: BOX, side: "inside", gesture: ask("dailyAsk"), done: dailyCard },
    { id: "register", quest: true, target: "[data-auto-draft-register]", side: "left", gesture: { click: true }, done: registered },
    { id: "question", quest: true, target: `${TALK} [data-desk-ask-choice="1"]`, side: "right", gesture: { click: true }, done: picked },
    // A job by a condition, and a call: said whole, the bot makes each outright under its answer.
    { id: "wait", quest: true, target: BOX, side: "inside", gesture: ask("waitAsk"), done: waitMade },
    { id: "call", quest: true, target: BOX, side: "inside", gesture: ask("callAsk"), done: callMade },
    // The practice skips to tomorrow 09:00, which the step begins when the learner comes to it.
    { id: "morning", target: '[data-auto-bottom-ask="call"]', side: "left", wait: true, enter: { kind: MORNING, payload: {} }, done: ringing },
    { id: "done", quest: true, target: '[data-auto-bottom-ask-choice="0"]', side: "left", gesture: { click: true }, done: called },
    { id: "glance", quest: true, target: '[data-room-panel-tab="automations"]', side: "left", gesture: { click: true }, shown: `[data-auto-row="${AUTOMATION.daily}"]` },
    // What else the bot takes, said in words.
    { id: "more", side: "center" },
  ],
});
