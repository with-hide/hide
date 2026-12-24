// Running several agents: a second one beside the lead, a reviewer the lead is
// asked for in words, what waits in Needs You against what only finished, an
// answer in the agent's own terminal, and the file it made opened beside it.

import { chapter } from "../chapter";
import { AGENTS_WORLD, besideLead, LEAD, REV, type AgentsModel } from "../worlds/agents";

const pane = (id: string) => `[data-pane-view="${id}"]`;
const row = (id: string) => `[data-task-row="${id}"]`;
const say = (pane: string, text: string) => ({ type: { pane, text } });

export default chapter<AgentsModel>({
  id: "agents",
  number: 2,
  version: 2,
  // Version 1 ran on through closing, reopening and the file tree, so a learner partway through starts over, and one who finished stays finished.
  resumeStep: () => 0,
  world: AGENTS_WORLD,
  steps: [
    // Hide's own split starts a second terminal beside the first; an agent is started in it as in any terminal.
    { id: "beside", quest: true, target: pane(LEAD), command: "split_right", done: besideLead },
    // Any words ask the lead for a reviewer; then the docs agent finishes into Unread while the reviewer asks into Needs You.
    { id: "words", quest: true, target: pane(LEAD), gesture: say(LEAD, "Start a reviewer for the checkout fix"), begun: (model) => model.stage >= 1, done: (model) => model.stage >= 3 },
    { id: "ask", quest: true, target: row(REV), gesture: { click: true }, done: (model) => model.looked || model.stage >= 4 },
    { id: "answer", quest: true, target: pane(REV), gesture: say(REV, "Yes, run it"), begun: (model) => model.stage >= 4, done: (model) => model.stage >= 5 },
    // The file under the row marked 볼 것 opens in focus mode beside the agent that opened it; the row goes to the agent only.
    { id: "look", quest: true, target: `${row(REV)} [data-look-chip]`, gesture: { click: true }, done: (model) => model.viewed },
  ],
});
