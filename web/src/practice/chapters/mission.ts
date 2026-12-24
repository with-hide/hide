// The mission flow (flow 3), where the first run and the sidebar's invitation land: one job
// carried from the learner's request to the report, as a mission, at the pace
// an agent works: moving sign-in to email links, six parts two workers at a
// time. The learner asks a Conductor for a plan with `/hide-mission`, opens it
// from the pane's mission chip as a card tab on a desk, the pane
// staying beside it, and approves it in the terminal; the pane head's
// second row lists the child agents the Conductor starts; when it has a question
// it lands in the sidebar's 내 차례, where the learner opens it and answers on the
// map. What the work left is the Conductor's report and a new memory in the
// Project's Memory.

import { chapter } from "../chapter";
import { CONDUCTOR, DECISION_CARD, MISSION_WORLD, missionLeft, missionShown, showsMemory, type MissionModel } from "../worlds/mission";

const PANE = `[data-pane-view="${CONDUCTOR}"]`;
const CHIP = `${PANE} [data-pane-mission-chip]`;
/** The banner's recommended choice, or, while the map is not open, the chip that opens it. */
const ANSWER = `[data-mission-recommended], body:not(:has([data-mission-recommended])) ${CHIP}`;
/** The banner's 답하기, which sends the marked choice; while the map is not open, the chip that opens it. */
const SEND = `[data-mission-answer-send], body:not(:has([data-mission-answer-send])) ${CHIP}`;
/** The question and its choices, which both answers are pressed in. */
const DECISION = '[data-mission-banner="decision"]';
/** The sign-in screen's worker, the one that runs longest: the list holds it once the survey is done. */
const SCREEN = "ui";
/** The card tab's ✕, which puts the mission's card away. */
const CLOSE = '[role="tab"][data-tab-kind="card"] button';

export default chapter<MissionModel>({
  id: "mission",
  number: 3,
  next: "overview",
  version: 18,
  since: "1.2.7",
  world: MISSION_WORLD,
  preview: "mission",
  steps: [
    // The situation, handed over with `/hide-mission` from the first step: the Conductor plans for a few seconds before the plan stands.
    // The screen is seen alone a moment first, since it is the first a newcomer meets.
    { id: "intro", quest: true, target: PANE, scene: 2400, gesture: { type: { pane: CONDUCTOR, words: "practice.mission.world.example" } }, done: (model) => model.stage >= 1 },
    { id: "thinking", target: PANE, wait: true, done: (model) => model.stage >= 2 },
    // The chip opens the whole plan as a card tab on the desk, beside the pane; a first plan also opens the chip's popover once.
    { id: "chip", quest: true, target: CHIP, gesture: { click: true }, done: missionShown },
    { id: "plan", target: "[data-mission]" },
    // The go is said to the Conductor in the terminal, because Hide has no button that starts a mission.
    { id: "approve", quest: true, target: PANE, gesture: { type: { pane: CONDUCTOR, words: "practice.mission.world.approve" } }, done: (model) => model.stage >= 3 },
    // The children button at the left end of the pane head's second row opens the list of the workers started; the turn words beside it open the turn card.
    { id: "children", quest: true, target: `[data-pane-tree="${CONDUCTOR}"]`, gesture: { click: true }, shown: `[data-agent-child="${SCREEN}"]` },
    // The workers run until the Conductor has a question; the chip counts the parts as they finish.
    { id: "running", target: CHIP, wait: true, done: (model) => model.stage >= 5 },
    // The question lands in 내 차례; the row opens the Conductor.
    { id: "needsyou", quest: true, target: `[data-task-row="${CONDUCTOR}"]`, gesture: { click: true }, done: (model) => model.looked || model.stage >= 6 },
    // The map's banner takes the answer: a choice marked, then sent with 답하기 (PRD mission-human-gate B19), or `직접 답하기…`;
    // words said to the Conductor answer it too.
    { id: "answer", quest: true, target: ANSWER, about: DECISION, gesture: { click: true }, shown: '[data-mission-option][aria-checked="true"]', done: (model) => model.stage >= 6 },
    { id: "send", target: SEND, about: DECISION, gesture: { click: true }, done: (model) => model.stage >= 6 },
    // What the answer changed runs to the end by itself: the workers finish and the Conductor reports.
    { id: "finishing", target: "[data-mission]", wait: true, done: (model) => model.stage >= 9 },
    // The card's ⚙ opens Settings › Mission: the default scope and the link to Settings › Models by purpose's agent list. Pointed at and read, never opened here.
    { id: "settings", target: "[data-detail-conductor-settings]" },
    // The card has shown what the mission did; its ✕ puts it away, the pane as it was.
    { id: "leave", quest: true, target: CLOSE, gesture: { click: true }, done: missionLeft },
    // ⇧⌘L opens Hide AI on its Memory tab; the rail icon would open it on 제안.
    { id: "memory", quest: true, target: '[data-lane-tool="memory"]', command: "open_project_memory", done: showsMemory },
    // What Memory is, on the card the decision became; the last bubble says what to do next.
    { id: "kept", target: `[data-memory-card="${DECISION_CARD}"]` },
  ],
});
