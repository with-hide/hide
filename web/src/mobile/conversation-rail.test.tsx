// @vitest-environment jsdom
// The phone's conversation is the desktop's (mission-131 phone-rail, mission-135 tray-phone): one conversation, the gallery's,
// put into the desktop's session thread and into the phone's draws the same messages under the same heads and the same steps on
// the same rail, by the same parts, the phone's at its own reading size.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { threadLines } from "../desk";
import { ThreadView } from "../components/desk/thread-view";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import { TooltipProvider } from "../components/ui/tooltip";
import { railConversation, railDeskThread } from "../gallery/railConversationData";
import { phoneLines } from "./messages";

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

/** The phone's conversation of the same updates, as its detail draws them: the desktop's thread at the phone's size. */
function phone(): Promise<HTMLElement> {
  const { lines } = phoneLines(railConversation(NOW), []);
  return render(<ThreadView job={null} agent="claude" lines={lines} views={null} composer={null} size="phone" onMission={noop} onSession={noop} outputOf={(output) => output} onOutput={noop} onCopy={() => Promise.resolve(true)} />);
}

/** Each step on a rail, in order: its mark and how the rail joins it to the steps before and after. */
const rail = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLElement>("[data-rail-mark]"), (step) => `${step.dataset.railMark} ${step.dataset.railLink}`);
/** Each message's head, in order: its writer's name. */
const heads = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLElement>("[data-desk-message-head] b"), (head) => head.textContent);

it("draws one conversation on the phone with the desktop's messages, faces and activity rail", async () => {
  const [desk, mobile] = [await desktop(), await phone()];
  // Finished, the turn's steps stand folded in one line; opened, on the phone as on the desktop (frame dqk_SRhC8M ③).
  for (const host of [desk, mobile]) {
    const trail = host.querySelector<HTMLElement>('[data-conversation-turn-trail="folded"] button');
    expect(trail).not.toBeNull();
    await act(async () => trail!.click());
    await laidOut();
  }
  // My words, then the agent's one message: its run, words between calls, a new session, a letter out, the answer in and
  // that session's end on one rail (frame dqk_SRhC8M); its closing words, after its last run, stand off it.
  const expected = ["step down", "step up down", "new up down", "letter up down", "letter up down", "done up"];
  expect(rail(desk)).toEqual(expected);
  expect(rail(mobile)).toEqual(expected);
  // Mine is a bubble at the right on the phone, as in a bot's conversation, with no face or name; the desktop's keeps both.
  expect([heads(desk), heads(mobile)]).toEqual([["Me", "Claude Code"], ["Claude Code"]]);
  const mine = (host: HTMLElement) => [host.querySelectorAll('[data-desk-message-mine] [data-desk-thread-words]').length, host.querySelectorAll("[data-my-face]").length];
  expect([mine(desk), mine(mobile)]).toEqual([[0, 1], [1, 0]]);
  // The letters, the new session and the end are the rail's own nodes on both, never a band or a line of the phone's.
  for (const node of ['[data-rail-mark="letter"][data-conversation-letter]', '[data-rail-mark="new"][data-desk-hide-part="spawn"]', '[data-rail-mark="done"][data-conversation-end="done"]']) {
    expect(mobile.querySelectorAll(node).length, node).toBe(desk.querySelectorAll(node).length);
    expect(mobile.querySelectorAll(node).length, node).toBeGreaterThan(0);
  }
  // The phone draws them at its reading size, the desktop at its own.
  expect(new Set(Array.from(mobile.querySelectorAll<HTMLElement>("[data-rail-mark]"), (step) => step.dataset.railSize))).toEqual(new Set(["phone"]));
  expect(new Set(Array.from(desk.querySelectorAll<HTMLElement>("[data-rail-mark]"), (step) => step.dataset.railSize))).toEqual(new Set(["desktop"]));
  // A run does not open on the phone: what ran stays on the computer.
  expect(mobile.querySelectorAll('[data-conversation-trail] [data-conversation-run="still"]').length).toBe(desk.querySelectorAll("[data-conversation-trail] [data-conversation-run]").length);
});
