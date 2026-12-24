// Flow 15 starts in a bot overview and ends when the practice AI joins.
import { chapter } from "../chapter";
import { BOTS_WORLD, CONNECTION, copied, joined, made, SENT, type BotsModel } from "../worlds/bots";

const OUTSIDE = '[data-desk-glance-part="outside"]';
const CREATE = "[data-desk-outside-connect]";
const NAME = "[data-access-create-name]";

export default chapter<BotsModel>({
  id: "bots",
  number: 15,
  section: "bots",
  version: 4,
  // In v2, steps 2 through 9 ran from opening the dialog through joining, which were v3's whole chapter; the Settings
  // steps and the tour after joining have no counterpart. v4 opens 외부 대화 before all of them; since mission-168 that
  // talk stands in 개요 itself (`바깥에서 온 대화`), so its first step only shows where.
  resumeStep: (version, step) => {
    const before = version === 2 ? step - 2 : version === 3 ? step : 0;
    return before >= 1 && before <= 7 ? before + 1 : 0;
  },
  since: "1.2.12",
  world: BOTS_WORLD,
  preview: "rows",
  steps: [
    { id: "open", target: OUTSIDE, scene: 1500 },
    { id: "create", quest: true, target: CREATE, gesture: { click: true }, shown: "[data-access-create-dialog]" },
    { id: "name", quest: true, target: NAME, about: "[data-access-create-dialog]", gesture: { type: { input: NAME, text: "nightly", open: CREATE } }, shown: "[data-access-create-submit]:not(:disabled)" },
    { id: "make", quest: true, target: "[data-access-create-submit]", about: "[data-access-create-dialog]", gesture: { click: true }, done: made },
    { id: "sentence", target: "[data-access-sentence-text]", about: "[data-access-sentence]" },
    { id: "copy", quest: true, target: "[data-access-sentence-copy]", about: "[data-access-sentence]", gesture: { click: true }, done: copied },
    { id: "send", target: "[data-access-sentence-close]", about: "[data-access-sentence]", gesture: { click: true }, shown: "body:not(:has([data-access-sentence])) [data-access-invite]" },
    // The AI runs the command a few seconds after the sentence went.
    { id: "waits", target: "[data-access-invite]", wait: true, enter: { kind: SENT, payload: {} }, done: joined },
    { id: "joined", target: `[data-desk-outside-connection="${CONNECTION}"]` },
  ],
});
