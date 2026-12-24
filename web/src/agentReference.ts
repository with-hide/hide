import { remoteTargetOfPane } from "./remote";
import { DRAG_CHIP_CLASS, holdShellDrag } from "./shellDrag";
import { rowBotFace } from "./deskBots";
import { localDeviceId, type AgentRow, type DeskSection, type SnapshotRest } from "./snapshot";

// An agent reference is the one line that names another pane for the agent
// in this one: `@<name> (pane <id> · <task>)`. The menu copies it, a
// sidebar row dropped on a terminal types it, and a pane header's @ types the
// one chosen from its list into that pane; the agent that reads it gives the
// pane id to `hide pane read`, `hide pane send` and `hide letter send`; a
// Hide Bot thread's reads `(thread <n>, device <id>)`, which it gives to `hide thread read <n> --device <id>`.
// A pane of this machine is named bare (`w9J:p52`); a pane of a connected
// device carries its full address (`remote:<device>:pane:w2:p7`), because a
// bare id names a pane only on the machine of whoever reads it.

/** A task label longer than this is cut, so a reference stays one short line. */
const TASK_LIMIT = 80;

/** One line of text: control characters (a newline would submit the prompt) become spaces. */
function oneLine(text: string, limit: number): string {
  const flat = Array.from(text.replace(/\p{Cc}/gu, " ").replace(/\s+/g, " ").trim());
  // Cut by code point, so an emoji is never split into a lone surrogate.
  return flat.length > limit ? `${flat.slice(0, limit - 1).join("")}…` : flat.join("");
}

/** The reference text for a pane: its name, the id a reader on this machine addresses it by, and the task it does when one is known. */
export function referenceText(name: string, id: string, task?: string | null): string {
  const named = oneLine(name, TASK_LIMIT);
  const doing = task ? oneLine(task, TASK_LIMIT) : "";
  const detail = [`pane ${id}`, doing && doing !== named ? doing : ""].filter(Boolean).join(" · ");
  return named && named !== id ? `@${named} (${detail})` : `@${detail}`;
}

/**
 * A Hide Bot thread's reference, shaped as a pane's is: its bot, its number and its first post's title, then its
 * address, `(thread 11, device <id>)`, which the reader gives to `hide thread read 11 --device <id>`. The number is
 * the core's of the machine whose window copies it, so the address names that machine: read on another machine,
 * which may keep a thread of the same number, the command refuses instead of reading that one.
 */
export function threadReference(bot: string, thread: number, title: string, device: string): string {
  return `@${oneLine(`${bot} #${thread} ${title}`, TASK_LIMIT)} (thread ${thread}, device ${device})`;
}

/**
 * A Hide Bot thread of this machine's core as its row's menu copies it and a pane's `@` types it (mission-132): its
 * bot's name, its number and title, and `device`, this machine's id (`threadReference`).
 */
export function threadRowReference(row: { number: number; title: string; bot?: string | null }, desk: Pick<DeskSection, "bots"> | null | undefined, device: string): string {
  return threadReference(rowBotFace(row, desk).name, row.number, row.title, device);
}

/** An agent's reference: the name the engine knows it by, else its kind, then its task label. */
export function agentReference(agent: Pick<AgentRow, "pane_id" | "given_name" | "agent_kind" | "identity_label">): string {
  return referenceText(agent.given_name || agent.agent_kind, agent.pane_id, agent.identity_label);
}

/** The device a pane belongs to: its remote target, else this machine. */
export function paneDevice(rest: SnapshotRest | null, paneId: string): string {
  return remoteTargetOfPane(rest, paneId) ?? localDeviceId(rest);
}

/**
 * Whether `reference` can be typed into `target`: another pane on the same
 * device, or a device's pane typed into a pane of this machine, which takes
 * its full address. A bare id of this machine typed into a device's pane
 * would name that device's pane, and a device's address typed into another
 * device's is not one that device can reach.
 */
export function referenceLands(rest: SnapshotRest | null, reference: string, target: string): boolean {
  if (reference === target) return false;
  const to = paneDevice(rest, target);
  return paneDevice(rest, reference) === to || to === localDeviceId(rest);
}

/**
 * Whether this machine's Hide Bot thread references can be typed into `target` (mission-132): a pane of this machine,
 * whose agent reads the threads of this machine's core; a device's agent would be refused
 * (`thread_on_another_device`), and with no id of this machine known the address could name another one.
 */
export function threadsLand(rest: SnapshotRest | null, target: string): boolean {
  const here = localDeviceId(rest);
  return here !== "" && paneDevice(rest, target) === here;
}

/** One sidebar row's drag: which pane it names and the text a drop types. */
export type AgentDrag = { paneId: string; text: string };
export const agentDrag: { current: AgentDrag | null } = { current: null };

/**
 * The drag ends on the native dragend, which the window hears while the row
 * is still in the page. A row can re-sort away mid-drag, and a removed row
 * fires no dragend, so the first mouse event after the drag (none fire during
 * one) ends it too; a held drag would otherwise keep every hover card shut.
 */
export function beginAgentDrag(agent: Parameters<typeof agentReference>[0], event: { dataTransfer: DataTransfer }): void {
  const item = { paneId: agent.pane_id, text: agentReference(agent) };
  event.dataTransfer.effectAllowed = "copy";
  event.dataTransfer.setData("text/plain", item.text);
  // The row's own button is a transparent cover, so the drag shows the text a drop types.
  const chip = document.createElement("div");
  chip.className = `fixed left-0 top-0 -translate-y-full ${DRAG_CHIP_CLASS}`;
  chip.textContent = item.text;
  document.body.append(chip);
  event.dataTransfer.setDragImage(chip, 0, 0);
  setTimeout(() => chip.remove(), 0);
  agentDrag.current = item;
  // The same mark an Explorer file drag holds, so a browser display gives the drop its place.
  const release = holdShellDrag("file");
  const end = () => {
    window.removeEventListener("dragend", end, true);
    window.removeEventListener("mousemove", end, true);
    window.removeEventListener("pointerdown", end, true);
    if (agentDrag.current === item) agentDrag.current = null;
    release();
  };
  window.addEventListener("dragend", end, true);
  window.addEventListener("mousemove", end, true);
  window.addEventListener("pointerdown", end, true);
}

/**
 * The agents a pane's @ can name, in the order given: every agent whose
 * reference lands in `paneId` (`referenceLands`).
 */
export function mentionCandidates<A extends Pick<AgentRow, "pane_id">>(rest: SnapshotRest | null, agents: readonly A[], paneId: string): A[] {
  return agents.filter((agent) => referenceLands(rest, agent.pane_id, paneId));
}
