// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { createActions } from "../../actions";
import { ESCAPE_PLACE } from "../../escapeStops";
import { installKeyboard } from "../../keyboard";
import { useUiStore } from "../../ui";
import { TooltipProvider } from "../ui/tooltip";
import { DeskComposer } from "./desk-composer";

// Mission-132 (focus option 나): in Hide Bot's room Escape stops only the turn of the place the keyboard is in. The
// operator clicked the bot's own box, pressed Escape and the thread at the right stopped; the box the keyboard is in
// shows it calmly, one grey step brighter, and `esc` stands beside the ■ it would press.

const noop = () => undefined;

type Room = { bot?: () => void; thread?: () => void; other?: () => void };

async function mountRoom(room: Room) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const remove = installKeyboard(createActions(() => true));
  onTestFinished(async () => {
    remove();
    await act(async () => root.unmount());
    container.remove();
  });
  const box = (label: string, stop: (() => void) | undefined) => (
    <DeskComposer value="" label={label} placeholder="" answering={stop !== undefined} onStop={stop} onChange={noop} onSend={noop} />
  );
  const draw = (next: Room) => root.render(
    <TooltipProvider>
      <main>{box("bot", next.bot)}</main>
      <aside tabIndex={-1} {...{ [ESCAPE_PLACE]: "true" }} data-place="thread">
        <button type="button" data-thread-word="true">words</button>
        {box("thread", next.thread)}
      </aside>
      {"other" in next ? <aside tabIndex={-1} {...{ [ESCAPE_PLACE]: "true" }}>{box("other", next.other)}</aside> : null}
    </TooltipProvider>,
  );
  await act(async () => draw(room));
  const field = (label: string) => container.querySelector<HTMLTextAreaElement>(`textarea[aria-label="${label}"]`)!;
  const composer = (label: string) => field(label).closest<HTMLElement>("[data-desk-composer]")!;
  return {
    container,
    field,
    redraw: (next: Room) => act(async () => draw(next)),
    frame: (label: string) => composer(label).querySelector("[data-desk-composer-frame]")!.getAttribute("data-desk-composer-frame"),
    esc: (label: string) => composer(label).querySelector("[data-desk-composer-esc]"),
    press: async (from: HTMLElement) => {
      await act(async () => from.focus());
      await act(async () => {
        from.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      });
    },
  };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  useUiStore.setState({ screen: { kind: "desk" }, escapeLayers: [], escapeStops: [], overlay: "none", pendingClose: null });
  onTestFinished(() => {
    vi.unstubAllGlobals();
  });
});

it("leaves a working thread alone on Escape in the bot's box, and stops only it on Escape in its own box", async () => {
  const thread = vi.fn();
  const room = await mountRoom({ thread });
  await room.press(room.field("bot"));
  expect(thread).not.toHaveBeenCalled();
  expect(room.frame("bot")).toBe("focus");
  expect(room.frame("thread")).toBe("rest");
  expect(room.esc("thread")).toBeNull();

  await room.press(room.field("thread"));
  expect(thread).toHaveBeenCalledTimes(1);
  expect(room.frame("thread")).toBe("focus");
  expect(room.frame("bot")).toBe("rest");
  expect(room.esc("thread")?.textContent).toBe("esc");
});

it("stops the thread on Escape anywhere in its panel, with `esc` drawn only while its box has the keyboard", async () => {
  const thread = vi.fn();
  const room = await mountRoom({ thread });
  await room.press(room.container.querySelector<HTMLElement>("[data-thread-word]")!);
  expect(thread).toHaveBeenCalledTimes(1);
  expect(room.esc("thread")).toBeNull();
  expect(room.frame("thread")).toBe("rest");
});

it("stops the bot's own turn from its box and leaves the thread's running", async () => {
  const bot = vi.fn();
  const thread = vi.fn();
  const room = await mountRoom({ bot, thread });
  await room.press(room.field("bot"));
  expect(bot).toHaveBeenCalledTimes(1);
  expect(thread).not.toHaveBeenCalled();
  expect(room.esc("bot")).not.toBeNull();
  expect(room.esc("thread")).toBeNull();
});

it("with the keyboard in no box, stops the one turn running and nothing while two run", async () => {
  const thread = vi.fn();
  const other = vi.fn();
  const room = await mountRoom({ thread, other });
  await room.press(document.body);
  expect(thread).not.toHaveBeenCalled();
  expect(other).not.toHaveBeenCalled();

  await room.redraw({ thread, other: undefined });
  await room.press(document.body);
  expect(thread).toHaveBeenCalledTimes(1);
  expect(other).not.toHaveBeenCalled();
});

it("draws no `esc` in a box with the keyboard while no turn runs", async () => {
  const room = await mountRoom({});
  await room.press(room.field("thread"));
  expect(room.frame("thread")).toBe("focus");
  expect(room.esc("thread")).toBeNull();
});
