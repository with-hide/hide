// @vitest-environment jsdom
// The phone's conversation is the desktop's (mission-131 phone-rail): one conversation, the gallery's, put into the
// desktop's session thread and into the phone's rows draws the same messages under the same heads and the same steps on
// the same rail, by the same parts, the phone's at its own reading size.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { threadLines } from "../desk";
import { ThreadView } from "../components/desk/thread-view";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import { conversationRows, conversationTurns } from "../components/conversation/rows";
import { TooltipProvider } from "../components/ui/tooltip";
import { railConversation, railDeskThread } from "../gallery/railConversationData";
import { PhoneConversationRow, phoneLines, phoneMessages, type ShownFiles } from "./messages";

// The desktop's thread imports the terminal, whose colours read a canvas a test window does not have.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

let mounted: ReturnType<typeof createRoot>[] = [];
let laidOut: () => Promise<void>;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  ({ laidOut } = watchResizes());
  layOutConversation();
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode): Promise<HTMLElement> {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
  await laidOut();
  return container;
}

const noop = () => undefined;
const NOW = Date.UTC(2026, 11, 5, 14, 0);

/** The desktop's session thread of the conversation, as a pane's conversation mode draws it. */
function desktop(): Promise<HTMLElement> {
  const thread = railDeskThread(NOW);
  const lines = threadLines(thread.updates, thread.parts, (name) => ({ name, mark: null, agent_kind: null }));
  return render(<ThreadView job={null} agent="claude" lines={lines} views={null} composer={null} onMission={noop} onSession={noop} outputOf={(output) => output} onOutput={noop} onCopy={() => Promise.resolve(true)} />);
}

/** The phone's conversation of the same updates, as its detail draws them. */
function phone(): Promise<HTMLElement> {
  const turns = conversationTurns(phoneLines(railConversation(NOW), []).lines);
  const files: ShownFiles = (message) => (message.text.trim() ? { message } : null);
  const { rows, places } = phoneMessages(conversationRows(turns, { working: false, open: new Set(), handed: false, foot: false }), files);
  return render(
    <ol>
      {rows.map((row, index) => <PhoneConversationRow key={row.key} row={row} place={places[index]!} agent="claude" open={new Set()} onToggle={noop} onSession={() => null} files={files} foot={null} />)}
    </ol>,
  );
}

/** Each step on a rail, in order: its mark and how the rail joins it to the steps before and after. */
const rail = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLElement>("[data-rail-mark]"), (step) => `${step.dataset.railMark} ${step.dataset.railLink}`);
/** Each message's head, in order: its writer's name. */
const heads = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLElement>("[data-desk-message-head] b"), (head) => head.textContent);

it("draws one conversation on the phone with the desktop's messages, faces and activity rail", async () => {
  const [desk, mobile] = [await desktop(), await phone()];
  // My words, then the agent's one message: a thought, its run, words between calls, a new session, a letter out, the
  // answer in, that session's end and the next run on one rail; its closing words stand off the rail.
  const expected = ["step down", "step up down", "step up down", "new up down", "letter up down", "letter up down", "done up down", "step up"];
  expect(rail(desk)).toEqual(expected);
  expect(rail(mobile)).toEqual(expected);
  expect(heads(mobile)).toEqual(heads(desk));
  expect(heads(mobile)).toHaveLength(2);
  // The writers' faces are the desktop's: mine and the agent's logo.
  expect(mobile.querySelectorAll("[data-my-face]")).toHaveLength(desk.querySelectorAll("[data-my-face]").length);
  // The letters, the new session and the end are the rail's own nodes on both, never a band or a line of the phone's.
  for (const node of ['[data-rail-mark="letter"][data-conversation-letter]', '[data-rail-mark="new"][data-desk-hide-part="spawn"]', '[data-rail-mark="done"][data-conversation-end="done"]']) {
    expect(mobile.querySelectorAll(node).length, node).toBe(desk.querySelectorAll(node).length);
    expect(mobile.querySelectorAll(node).length, node).toBeGreaterThan(0);
  }
  // The phone draws them at its reading size, the desktop at its own.
  expect(new Set(Array.from(mobile.querySelectorAll<HTMLElement>("[data-rail-mark]"), (step) => step.dataset.railSize))).toEqual(new Set(["phone"]));
  expect(new Set(Array.from(desk.querySelectorAll<HTMLElement>("[data-rail-mark]"), (step) => step.dataset.railSize))).toEqual(new Set(["desktop"]));
  // A run does not open on the phone: what ran stays on the computer.
  expect(mobile.querySelectorAll('[data-conversation-run="still"]').length).toBe(desk.querySelectorAll("[data-conversation-run]").length);
});
