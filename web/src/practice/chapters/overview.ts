// Flow 1: the three parts of the screen, pointed at on a window with work in them, and ⌘K to find.

import { chapter } from "../chapter";
import { TOUR_WORLD, type TourModel } from "../worlds/tour";

export default chapter<TourModel>({
  id: "overview",
  number: 1,
  version: 6,
  world: TOUR_WORLD,
  preview: "zones",
  steps: [
    { id: "parts", zones: true },
    { id: "left", target: "[data-sidebar-box] [data-sidebar]" },
    { id: "lenses", quest: true, target: "[data-sidebar-lens]", command: "toggle_sidebar_lens", done: (model) => model.seen.length === 2 },
    { id: "search", quest: true, target: "[data-sidebar-search]", command: "search", gesture: { click: true }, done: (model) => model.searched, afterClose: true },
    // While the palette is up it holds the keyboard and the guide stays here; the next step comes when Esc or ⏎ closes it.
    { id: "center", target: "[data-agent-area]" },
    // The lane starts closed; the tool rail opens it on the tool pressed.
    { id: "lane", quest: true, target: '[data-lane-tool="project"]', gesture: { click: true }, done: (model) => model.tool === "project" },
    { id: "tools", target: "[data-lane-tool]" },
    { id: "devices", target: "[data-device-rail]" },
    { id: "end", zones: true },
  ],
});
