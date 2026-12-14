// Flow 8 starts in a bot overview and ends when the practice AI joins.
import { chapter } from "../chapter";
import { BOTS_WORLD, CONNECTION, copied, joined, made, SENT, type BotsModel } from "../worlds/bots";

const CREATE = "[data-desk-glance-connection-new]";
const NAME = "[data-access-create-name]";

export default chapter<BotsModel>({
  id: "bots",
  number: 8,
  version: 3,
  since: "1.2.12",
  world: BOTS_WORLD,
  quest: true,
  preview: "rows",
  steps: [
    { id: "create", quest: true, target: CREATE, scene: 1500, side: "left", gesture: { click: true }, shown: "[data-access-create-dialog]" },
    { id: "name", quest: true, target: NAME, side: "bottom", gesture: { type: { input: NAME, text: "nightly", open: CREATE } }, shown: "[data-access-create-submit]:not(:disabled)" },
    { id: "make", quest: true, target: "[data-access-create-submit]", side: "left", gesture: { click: true }, done: made },
    { id: "sentence", target: "[data-access-sentence-text]", side: "bottom" },
    { id: "copy", quest: true, target: "[data-access-sentence-copy]", side: "left", gesture: { click: true }, done: copied },
    { id: "send", target: "[data-access-sentence-close]", side: "left", gesture: { click: true }, shown: "body:not(:has([data-access-sentence])) [data-access-invite]" },
    // The AI runs the command a few seconds after the sentence went.
    { id: "waits", target: "[data-access-invite]", side: "left", wait: true, enter: { kind: SENT, payload: {} }, done: joined },
    { id: "joined", target: `[data-desk-glance-connection="${CONNECTION}"]`, side: "left" },
  ],
});
