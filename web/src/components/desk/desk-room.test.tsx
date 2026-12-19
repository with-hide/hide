// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { installKeyboardOwner, noteDeskFocusSide } from "../../viewFocus";
import { DeskChatHead, DeskRoom } from "./desk-room";

// Review round 1 of mission-141 open-list, R1: in a window too narrow for the left beside the thread, the thread shrinks
// to its strip, and the thread itself stays mounted under it, hidden, since it owns what the left draws of it.

const roots: Root[] = [];
let width = 0;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(() => ({ width, height: 800, left: 0, top: 0, right: width, bottom: 800, x: 0, y: 0, toJSON: () => ({}) }));
});
afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  document.body.innerHTML = "";
  noteDeskFocusSide("none");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function room(at: number, expanded = false) {
  width = at;
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(
    <TooltipProvider>
      <DeskRoom chat={<p>chat</p>} side={<p data-side="thread">thread</p>} panel={<p data-panel="left">left</p>} strip={<p data-strip="true">‹</p>} expanded={expanded} widths={{ view_width: null, session_width: null }} onDim={() => undefined} onWidth={() => undefined} />
    </TooltipProvider>,
  ));
  return host;
}

it("keeps the thread mounted, hidden, under its strip in a narrow room, and shows it again in a wide one", async () => {
  const narrow = await room(600);
  expect(narrow.querySelector("[data-strip]")).not.toBeNull();
  expect(narrow.querySelector("[data-side='thread']"), "still mounted").not.toBeNull();
  expect(narrow.querySelector("[data-desk-side-body]")?.getAttribute("data-desk-side-body")).toBe("hidden");
  expect(narrow.querySelector("[data-desk-side-body]")?.className).toContain("hidden");
  const wide = await room(1600);
  expect(wide.querySelector("[data-strip]")).toBeNull();
  expect(wide.querySelector("[data-desk-side-body]")?.getAttribute("data-desk-side-body")).toBe("shown");
});

// Mission-163: the conversation's `⋯` with `Start a new topic` stands in the room's head once the room holds a conversation.
it("puts the conversation's menu in the head only while there is a conversation to start over from", async () => {
  const head = async (onTopic: (() => void) | null) => {
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    roots.push(root);
    await act(async () => root.render(<TooltipProvider><DeskChatHead onTopic={onTopic} /></TooltipProvider>));
    return host;
  };
  expect((await head(null)).querySelector("[data-desk-room-more]")).toBeNull();
  const shown = await head(() => undefined);
  expect(shown.querySelector("[data-desk-room-more]")?.getAttribute("aria-label")).toBe("Conversation menu");
});

// Doop frame 23 section 2: a thread's left is a card set in over half the scrim, its left border on the edge that drags
// its width, so a press on that border takes the edge and none falls between them through to the dim; covering the
// room, where no edge stands, it is set in on its left too.
it("draws a thread's left as a card over half the scrim, its left border on its width's edge", async () => {
  const host = await room(1600);
  const place = host.querySelector<HTMLElement>("[data-desk-tab-panel='left']")!;
  const edge = host.querySelector<HTMLElement>("[data-desk-edge='view']")!;
  expect(host.querySelector("[data-desk-left-card] [data-panel='left']")).not.toBeNull();
  expect(host.querySelector("[data-desk-dim]")?.className).toContain("bg-scrim/50");
  // The edge is centred on the place's left side, and the card starts there, set in on its other three sides alone.
  const leftSide = Number.parseFloat(place.style.right) + Number.parseFloat(place.style.width);
  const reach = leftSide - Number.parseFloat(edge.style.right);
  expect(reach).toBeGreaterThan(0);
  expect(reach).toBeLessThan(8);
  expect(place.className).toContain("py-sm pr-sm");
  expect(place.className).not.toContain("pl-sm");
  const covering = await room(1600, true);
  expect(covering.querySelector("[data-desk-edge='view']")).toBeNull();
  expect(covering.querySelector("[data-desk-tab-panel='left']")?.className).toContain("pl-sm");
  // Floating left dims the main conversation with its own scrim, so no soft room veil stacks over it.
  expect(host.querySelector("[data-desk-veil]")).toBeNull();
});

it("veils only the non-typing side with --pane-veil-soft when both sides show, moves on press without blocking clicks, and omits veils when only one side shows", async () => {
  const uninstall = installKeyboardOwner();
  try {
    width = 1200;
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    roots.push(root);
    let mainClicked = 0;
    let sideClicked = 0;

    const renderRoom = async (props: { side?: React.ReactNode; wide?: boolean; at?: number } = {}) => {
      if (props.at !== undefined) width = props.at;
      await act(async () => root.render(
        <TooltipProvider>
          <DeskRoom
            head={<div data-desk-chat-head="true">마케팅</div>}
            chat={<div className="flex flex-1 flex-col"><button type="button" data-main-action onClick={() => { mainClicked++; }}>main</button><textarea data-main-input /></div>}
            side={props.side === undefined ? <div className="flex flex-1 flex-col"><button type="button" data-side-action onClick={() => { sideClicked++; }}>side</button><textarea data-side-input /></div> : props.side}
            wide={props.wide}
            widths={{ view_width: null, session_width: null }}
            onDim={() => undefined}
            onWidth={() => undefined}
          />
        </TooltipProvider>,
      ));
    };

    await renderRoom();
    const chatVeil = () => host.querySelector<HTMLElement>("[data-desk-chat-column] [data-desk-veil]");
    const sideVeil = () => host.querySelector<HTMLElement>("[data-desk-session-panel] [data-desk-veil]");

    // Focus in thread/right panel: main conversation gets the soft veil, right panel stays unveiled, room head stays outside both.
    await act(async () => {
      host.querySelector<HTMLElement>("[data-side-input]")!.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    });
    expect(chatVeil()?.dataset.deskVeil).toBe("true");
    expect(chatVeil()?.className).toContain("bg-pane-veil-soft");
    expect(chatVeil()?.className).toContain("pane-veil");
    expect(chatVeil()?.className).toContain("pointer-events-none");
    expect(chatVeil()?.className).toContain("opacity-100");
    expect(sideVeil()?.dataset.deskVeil).toBe("false");
    expect(sideVeil()?.className).toContain("opacity-0");
    expect(host.querySelector("[data-desk-chat-head] [data-desk-veil]")).toBeNull();

    // Pressing in the veiled main conversation still fires its click and moves the soft veil to the right panel.
    const mainBtn = host.querySelector<HTMLButtonElement>("[data-main-action]")!;
    await act(async () => {
      mainBtn.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      mainBtn.click();
    });
    expect(mainClicked).toBe(1);
    expect(chatVeil()?.dataset.deskVeil).toBe("false");
    expect(sideVeil()?.dataset.deskVeil).toBe("true");

    // Works across any right-panel tab (e.g. files or automations without a composer box) and pressing there moves the veil back.
    await renderRoom({ side: <div data-room-panel="automations"><button type="button" data-side-action onClick={() => { sideClicked++; }}>auto</button></div> });
    expect(sideVeil()?.dataset.deskVeil).toBe("true");
    expect(chatVeil()?.dataset.deskVeil).toBe("false");
    const autoBtn = host.querySelector<HTMLButtonElement>("[data-side-action]")!;
    await act(async () => {
      autoBtn.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      autoBtn.click();
    });
    expect(sideClicked).toBe(1);
    expect(chatVeil()?.dataset.deskVeil).toBe("true");
    expect(sideVeil()?.dataset.deskVeil).toBe("false");

    // Outside focus (menu, sidebar, or inactive window) removes the veil from both sides.
    await act(async () => { noteDeskFocusSide("none"); });
    expect(chatVeil()?.dataset.deskVeil).toBe("false");
    expect(sideVeil()?.dataset.deskVeil).toBe("false");

    // Panel closed (folded), widened over the room, or narrow floating panel (only one side takes input): no veil anywhere.
    await act(async () => { noteDeskFocusSide("centre"); });
    await renderRoom({ side: null });
    expect(host.querySelector("[data-desk-veil]")).toBeNull();

    await renderRoom({ wide: true });
    expect(host.querySelector("[data-desk-veil]")).toBeNull();

    // Re-mount at narrow width so useRoomWidth measures 600 (< chatMin + sessionMin) and floats the panel over chat.
    await act(async () => root.unmount());
    roots.pop();
    const narrowRoot = createRoot(host);
    roots.push(narrowRoot);
    width = 600;
    await act(async () => narrowRoot.render(
      <TooltipProvider>
        <DeskRoom
          chat={<textarea data-main-input />}
          side={<textarea data-side-input />}
          widths={{ view_width: null, session_width: null }}
          onDim={() => undefined}
          onWidth={() => undefined}
        />
      </TooltipProvider>,
    ));
    expect(host.querySelector("[data-desk-session-panel]")?.getAttribute("data-desk-session-panel")).toBe("over");
    expect(host.querySelector("[data-desk-veil]")).toBeNull();
  } finally {
    await act(async () => uninstall());
  }
});
