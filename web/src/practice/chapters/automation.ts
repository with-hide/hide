// Flow 14: handing a daily job to a bot in words (mission-169, round-3), the chapter the What's new window's 1.5.1
// automation highlight opens. It starts in the room of 개발, a bot that already exists. The learner asks it to check
// new issues every morning at 9 and sends it; a few seconds later the bot answers with the automation's card, every line
// filled (언제 · 할 일 · 확인 · 알림 · 언제까지), and 등록 makes it, which the room's 자동화 tab then lists with its next run. The
// next morning comes by itself (the practice skips the night): the run posts in the automation's one thread, finds two new
// issues, and the main conversation tells it with the thread's line under its answer, which opens the thread (staged: no
// agent runs on a practice screen, `../worlds/automation.ts`).

import { chapter } from "../chapter";
import { AUTOMATION_ID, AUTOMATION_WORLD, DEV, ITEM, isMade, NIGHT, posted, replied, RUN_THREAD, told, type AutomationModel } from "../worlds/automation";

const BOX = "[data-desk-composer-input]";

export default chapter<AutomationModel>({
  id: "automation",
  number: 14,
  section: "bots",
  version: 3,
  since: "1.5.1",
  world: AUTOMATION_WORLD,
  quest: true,
  preview: "automation",
  steps: [
    // The room is seen first; the bot's tile brings the box back when the room was left.
    { id: "write", target: BOX, side: "inside", scene: 1500, gesture: { type: { input: BOX, words: "practice.automation.world.request", open: `[data-sidebar-bot="${DEV}"]` } } },
    { id: "post", quest: true, target: "[data-desk-composer-send]", side: "left", gesture: { click: true }, done: posted },
    // Its agent answers a few seconds later with the automation's card under its words.
    { id: "card", target: "[data-auto-draft]", side: "right", wait: true, done: replied },
    { id: "register", quest: true, target: "[data-auto-draft-register]", side: "left", gesture: { click: true }, done: isMade },
    { id: "tab", quest: true, target: '[data-room-panel-tab="automations"]', side: "left", gesture: { click: true }, shown: `[data-auto-row="${AUTOMATION_ID}"]` },
    // The night passes: the run starts at 09:00 in its own thread and ends with what it found. The world begins it when the learner comes here.
    { id: "morning", target: `[data-auto-row="${AUTOMATION_ID}"]`, side: "left", wait: true, enter: { kind: NIGHT, payload: {} }, done: told },
    // Only a run with something to see reaches the main conversation; its line opens the thread.
    { id: "result", quest: true, target: `[data-scroll-anchor="${ITEM.told}"] [data-desk-line="${RUN_THREAD}"] [data-desk-line-open]`, side: "bottom", gesture: { click: true }, shown: `[data-hide-bot-thread="${RUN_THREAD}"]` },
  ],
});
