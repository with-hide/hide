// Flow 14: a day with Hide, the default bot, as the learner's personal assistant (mission-169, round-3), the chapter the
// What's new window's 1.5.1 automation highlight opens, third in the practice's 봇 사용법 section (threads are the
// chapter before it). It opens in Hide's room on Hide telling what two of its automations found, each run's thread line
// under its words. The learner hands it three more jobs in words: a daily look at a course's question board, answered with
// a card to register (and one question the bot asks back), a wait on a flight's fare (a check the bot writes once and Hide
// runs every hour) and a call for tomorrow morning, each made outright under the bot's answer. The practice then skips the
// night: the call rings at the conversation's foot as that step comes up, and `했어` ends it; the 자동화 tab lists them
// all, and the last card says what else to hand the bot (staged: no agent runs on a practice screen,
// `../worlds/automation.ts`).

import { chapter } from "../chapter";
import { AUTOMATION, AUTOMATION_WORLD, BOT, callMade, called, dailyCard, ITEM, MORNING, picked, registered, waitMade, type AutomationModel } from "../worlds/automation";

/** The room's own conversation, which a thread open at the right has a box and lines of its own beside. */
const TALK = "[data-desk-chat-drop]";
const BOX = `${TALK} [data-desk-composer-input]`;
/** Words typed into the room's box and sent with its button; the bot's tile brings the box back when the room was left. */
const ask = (words: string) => ({ type: { input: BOX, words: `practice.automation.world.${words}`, open: `[data-sidebar-bot="${BOT}"]`, send: `${TALK} [data-desk-composer-send]` } });

export default chapter<AutomationModel>({
  id: "automation",
  number: 14,
  section: "bots",
  version: 5,
  since: "1.5.1",
  world: AUTOMATION_WORLD,
  quest: true,
  preview: "automation",
  steps: [
    // The room opens on the bot telling what its automations found, each run's thread line under its words.
    { id: "report", target: `${TALK} [data-scroll-anchor="${ITEM.told}"]`, side: "left", scene: 1500 },
    // A job by the clock: the bot answers with a card to check, then asks one thing back once it is registered.
    { id: "daily", quest: true, target: BOX, side: "inside", gesture: ask("dailyAsk"), done: dailyCard },
    { id: "register", quest: true, target: "[data-auto-draft-register]", side: "left", gesture: { click: true }, done: registered },
    { id: "question", quest: true, target: `${TALK} [data-desk-ask-choice="1"]`, side: "right", gesture: { click: true }, done: picked },
    // A job by a condition, and a call: said whole, the bot makes each outright under its answer.
    { id: "wait", quest: true, target: BOX, side: "inside", gesture: ask("waitAsk"), done: waitMade },
    { id: "call", quest: true, target: BOX, side: "inside", gesture: ask("callAsk"), done: callMade },
    // The practice skips to tomorrow 09:00 as the step comes up: the call rings at the conversation's foot.
    { id: "morning", quest: true, target: '[data-auto-bottom-ask-choice="0"]', side: "left", enter: { kind: MORNING, payload: {} }, gesture: { click: true }, done: called },
    { id: "glance", quest: true, target: '[data-room-panel-tab="automations"]', side: "left", gesture: { click: true }, shown: `[data-auto-row="${AUTOMATION.daily}"]` },
    // What else the bot takes, said in words.
    { id: "more", side: "center" },
  ],
});
