// Handing over a job and answering (the first chapter, where the sidebar's
// invitation and a newcomer land): one job from the learner's words to its
// result in five steps, at the pace an agent works. The learner writes the job
// after `/hide-mission`, says go once the plan stands, opens the mission's row
// when it comes up in the sidebar's 내 차례, answers its question on the map
// the row opened, and sees the pull requests stand in the order to merge.

import { chapter } from "../chapter";
import { CONDUCTOR, MISSION_ID, MISSION_WORLD, missionShown, type MissionModel } from "../worlds/mission";

const PANE = `[data-pane-view="${CONDUCTOR}"]`;
/** The mission's own row in 내 차례, whose press opens its map. */
const ROW = `[data-mission-ask-open="${MISSION_ID}"]`;
/** The map the row opens, and the question with its choices on it. */
const MAP = "[data-mission]";
const DECISION = '[data-mission-banner="decision"]';
/** `other` while nothing `selector` marks is on screen: the row again, once the learner closed the map. */
const without = (selector: string, other: string) => `body:not(:has(${selector})) ${other}`;
const say = (words: string) => ({ type: { pane: CONDUCTOR, words: `practice.mission.world.${words}` } });

export default chapter<MissionModel>({
  id: "mission",
  number: 1,
  version: 19,
  // Every step before was another one, so a learner partway through starts over, and one who finished stays finished.
  resumeStep: () => 0,
  world: MISSION_WORLD,
  steps: [
    // The screen is seen alone a moment first, since it is the first a newcomer meets.
    { id: "ask", target: PANE, scene: 1500, gesture: say("example"), begun: (model) => model.stage >= 1, done: (model) => model.stage >= 2 },
    // The go is said in the terminal, because Hide has no button that starts a mission.
    { id: "go", target: PANE, gesture: say("approve"), begun: (model) => model.stage >= 3, done: (model) => model.stage >= 5 },
    { id: "turn", target: ROW, gesture: { click: true }, done: (model) => missionShown(model) || model.stage >= 6 },
    // A choice marked, then sent with 답하기 (PRD mission-human-gate B19); an answer written there or said to the Conductor does as well.
    {
      id: "answer", target: `${DECISION}, ${without(DECISION, MAP)}, ${without(MAP, ROW)}`,
      gesture: { pick: { at: `[data-mission-recommended], ${without("[data-mission-recommended]", ROW)}`, path: ["[data-mission-answer-send]:not(:disabled)"] } },
      begun: (model) => model.stage >= 6, done: (model) => model.stage >= 9,
    },
    { id: "result", target: '[data-mission-turn-item="merge"]' },
  ],
});
