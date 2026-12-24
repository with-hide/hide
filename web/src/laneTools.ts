// The lane's tools, in the rail's order (PRD lane-two-columns D-07, D-11,
// D-14: the Project tool and the Project's Memory, then the checkout's
// Changes; Memory is its own tool again by the operator's decision of
// 2026-10-23, replacing D-20); missions are the page's mission screen, no tool
// (PRD mission-screen D-02), and the file tree is the viewing column's list
// column, no tool (operator decision 2026-12-12, mission-152). Kept apart from `workspace.ts` so the
// shortcut registry, which the desktop host's main process also reads, can
// name them without that module's screen graph.

export const TOOLS = ["project", "memory", "changes"] as const;
export type Tool = (typeof TOOLS)[number];

/** The rail's icons under the desk's button, in its order: the tools, and the file tree's folder among the checkout's. */
export const RAIL_ITEMS = ["project", "memory", "explorer", "changes"] as const satisfies readonly (Tool | "explorer")[];
export type RailItem = (typeof RAIL_ITEMS)[number];
