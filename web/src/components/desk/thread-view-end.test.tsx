// @vitest-environment jsdom
// What a session's conversation on the phone takes for its end as the box changes under the keyboard (docs/ui-behavior/phone-app/shared-parts.md).
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { forgetScrolls, keepScroll } from "../../conversationScroll";
import { phoneLines } from "../../mobile/messages";
import { TooltipProvider } from "../ui/tooltip";
import { layOutConversation, watchResizes } from "./thread-test-layout";
import { ThreadView, type Found } from "./thread-view";

// The conversation imports the terminal, whose colours read a canvas a test window does not have.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

const KEY = "test:session";
const noop = () => undefined;
const isBox = (target: Element) => target.matches("[data-desk-thread-conversation]");
let root: Root, host: HTMLElement, tall: number;
let laidOut: ReturnType<typeof watchResizes>["laidOut"];

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("innerHeight", 3_000);
  vi.stubGlobal("CSS", { escape: (text: string) => text });
  Element.prototype.scrollIntoView = noop;
  ({ laidOut } = watchResizes());
  layOutConversation({ viewport: () => tall, row: 40 });
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  forgetScrolls();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const draw = async (count: number, found: Found | null = null) => {
  const { lines } = phoneLines({ updates: [], parts: {}, sessions: {}, messages: Array.from({ length: count }, (_, at) => ({ id: at + 1, who: at % 2 ? "agent" : "you", text: `Message ${at + 1}`, truncated: false, at_ms: 1_000 * at })) } as never, []);
  await act(async () => root.render(<TooltipProvider><ThreadView job={null} agent="claude" lines={lines} views={null} composer={null} scrollKey={KEY} found={found} size="phone" onMission={noop} onSession={noop} outputOf={(output) => output} onOutput={noop} onCopy={() => Promise.resolve(true)} /></TooltipProvider>));
};
const box = () => host.querySelector<HTMLElement>("[data-desk-thread-conversation]")!;
const left = () => box().scrollHeight - box().scrollTop - box().clientHeight;

it("goes to the end from a place come back to that shows it as the box alone gets shorter, and holds the place through rows measured in the same layout", async () => {
  tall = 2_000;
  keepScroll(KEY, { anchor: "u1", offset: 0 });
  await draw(20);
  await laidOut();
  expect(host.querySelector('[data-scroll-anchor="u1"]')).not.toBeNull();
  tall = 200;
  await laidOut();
  expect(left()).toBeGreaterThan(500);
  tall = 2_000;
  await laidOut();
  tall = 200;
  await laidOut(isBox);
  expect(left()).toBe(0);
});

it("stays at a find's hit near the end as the keyboard goes or comes, where only a jump on purpose left the end", async () => {
  tall = 400;
  await draw(40);
  await laidOut();
  expect(left()).toBe(0);
  const hit = box().scrollTop - 100;
  Element.prototype.scrollIntoView = () => {
    if (box().scrollTop === hit) return;
    box().scrollTop = hit;
    box().dispatchEvent(new Event("scroll"));
  };
  const id = [...host.querySelectorAll<HTMLElement>("[data-desk-thread-message]")].at(-3)!.dataset.deskThreadMessage!;
  await draw(40, { id, term: "Message", at: "1" });
  expect(box().scrollTop).toBe(hit);
  tall = 200;
  await laidOut(isBox);
  expect(box().scrollTop).toBe(hit);
});
