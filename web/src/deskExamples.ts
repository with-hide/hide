// What a bot's empty room offers (Doop page gXHqHAqJfg, frame ③; operator
// decision 2026-12-09, Hide Bot thread 60): first tasks that are safe to press
// and show the work within a minute, one set while Hide has no project and one
// once it has. A project task names its project as an @project chip in the
// post, so the bot is told which project and the operator sees which one it
// was given: the bot's start folder, else the project the operator came from,
// else the first in the sidebar. `DeskEmpty` draws them.

import type { MessageKey } from "./i18n/catalogs";
import { markedMention, type DeskMention } from "./desk";
import { recentPlaces } from "./recent";
import { catalogWorkspaces, checkoutOfPane, type DeskBot, type SnapshotRest, type Workspace } from "./snapshot";

/** One example: its words, the kind of work under them, and whether the work changes nothing. */
export type DeskExample = { id: string; text: MessageKey; kind: MessageKey; readOnly: boolean };

/** With no project: what the bot can do, what it can run on, adding a project, and an automation that needs no web. */
export const START_EXAMPLES = [
  { id: "help", text: "desk.empty.start.help", kind: "desk.empty.askKind", readOnly: false },
  { id: "agents", text: "desk.empty.start.agents", kind: "desk.empty.lookKind", readOnly: true },
  { id: "add_project", text: "desk.empty.start.addProject", kind: "desk.empty.startKind", readOnly: false },
  { id: "automation", text: "desk.empty.start.automate", kind: "desk.empty.automateKind", readOnly: false },
] as const satisfies readonly DeskExample[];

/** With a project: one page about it, three things to fix, one small fix on a branch, and a morning summary. */
export const PROJECT_EXAMPLES = [
  { id: "summary", text: "desk.empty.project.summary", kind: "desk.empty.askKind", readOnly: true },
  { id: "find_three", text: "desk.empty.project.findThree", kind: "desk.empty.lookKind", readOnly: true },
  { id: "fix", text: "desk.empty.project.fix", kind: "desk.empty.fixKind", readOnly: false },
  { id: "automation", text: "desk.empty.project.daily", kind: "desk.empty.automateKind", readOnly: false },
] as const satisfies readonly DeskExample[];

/** A project as the `@` menu names it: its primary checkout's path, or its own for a folder with none. */
function projectMention(workspace: Workspace): DeskMention {
  return { kind: "project", id: workspace.checkouts.find((checkout) => checkout.is_primary)?.path ?? workspace.path, name: workspace.label };
}

/**
 * The project a room's examples hand the bot, or null while Hide lists none
 * (the no-project set shows): the bot's start folder while Hide lists it, else
 * the project of the place the operator was in last, else the first project.
 */
export function exampleProject(rest: SnapshotRest | null, bot: Pick<DeskBot, "project"> | null): DeskMention | null {
  const projects = catalogWorkspaces(rest);
  if (projects.length === 0) return null;
  const start = bot?.project && !bot.project.gone ? projects.find((project) => project.id === bot.project?.id) : undefined;
  if (start) return projectMention(start);
  for (const place of recentPlaces(rest)) {
    if (place.kind !== "pane") continue;
    const came = projects.find((project) => project.id === checkoutOfPane(rest, place.pane_id)?.workspace);
    if (came) return projectMention(came);
  }
  return projectMention(projects[0]!);
}

/** What a press posts: the example's words, led by its project's chip when it has one. */
export function examplePost(words: string, project: DeskMention | null): { text: string; mentions: DeskMention[] } {
  return project ? { text: `${markedMention(project)} ${words}`, mentions: [project] } : { text: words, mentions: [] };
}
