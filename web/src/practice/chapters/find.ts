// Finding earlier work: yesterday's session in ⌘K by a word said to it, its
// record, the pull request it made, and a task kept to look at again.

import { chapter } from "../chapter";
import { FIND_WORLD, findsLogin, LOGIN_SESSION, PR_NUMBER, shownDetail, type FindModel } from "../worlds/find";

const LOGIN = { type: { input: "[data-palette-input]", text: "login" } };
const TASK = '[data-task-row="copy"]';

export default chapter<FindModel>({
  id: "find",
  number: 3,
  version: 3,
  // Version 2 opened search, the record and the pull request in steps of their own, so a learner partway through starts over, and one who finished stays finished.
  resumeStep: () => 0,
  world: FIND_WORLD,
  steps: [
    // ⏎ opens the palette, then types into its empty field. Any word of yesterday's session finds it, not only the one the card suggests.
    { id: "type", quest: true, target: "[data-palette], body:not(:has([data-palette])) [data-sidebar-search]", command: "search", gesture: LOGIN, done: findsLogin },
    // Past the words ⏎ is the palette's own, which opens the row it highlights; closed with Esc, it opens and types again.
    { id: "pick", target: "[data-palette], body:not(:has([data-palette])) [data-sidebar-search]", command: "search", gesture: LOGIN, done: (model) => { const top = shownDetail(model); return top?.kind === "record" && top.session.session_id === LOGIN_SESSION.session_id; } },
    { id: "pr", quest: true, target: `[data-record-pr-row="${PR_NUMBER}"]`, gesture: { click: true }, done: (model) => { const top = shownDetail(model); return top?.kind === "pull_request" && top.number === PR_NUMBER; } },
    { id: "star", quest: true, target: TASK, gesture: { menu: { at: TASK, path: ['[data-menu-item="revisit"]'] } }, done: (model) => model.starred.includes("copy") },
  ],
});
