// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Composer, PageHead, ScreenHead } from "./layout";

// mission-184, P4 and P5 (operator decision 2026-12-24): a list's head goes low once the list is under it, a page's head is two lines
// beside its back button, and the reply field lights its send with something to send and keeps the cursor under a press of its buttons.

let container: HTMLElement;
let render: (node: React.ReactNode) => Promise<void>;
let unmount: () => Promise<void>;
const q = <T extends HTMLElement = HTMLElement>(selector: string) => container.querySelector<T>(selector)!;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  render = (node) => act(async () => root.render(node));
  unmount = async () => { await act(async () => root.unmount()); container.remove(); };
});
afterEach(async () => {
  await unmount();
  vi.unstubAllGlobals();
});

it("lowers a list's head while the list is off its top, and lets the line under it go with the list", async () => {
  await render(<div data-phone-scroller=""><ScreenHead title="모든 기기" line={<span data-line="">컴퓨터 2대</span>} /></div>);
  const box = q("[data-phone-scroller]");
  const head = q("header");
  expect(head.dataset.scrolled).toBe("false");
  expect(head.contains(q("[data-line]"))).toBe(false);
  const to = (top: number) => act(async () => { box.scrollTop = top; box.dispatchEvent(new Event("scroll")); });
  await to(40);
  expect(head.dataset.scrolled).toBe("true");
  await to(0);
  expect(head.dataset.scrolled).toBe("false");
});

it("stacks a page's title and its line beside one back button", async () => {
  await render(<PageHead back={{ label: "목록", onClick: () => undefined, tag: "t" }} title="제목" line="hide · main" titleEnd={<i data-chip="" />} />);
  const words = q("[data-phone-head-title]").parentElement!.parentElement!;
  expect(words.contains(q("[data-phone-head-line]"))).toBe(true);
  expect(words.contains(q("[data-chip]"))).toBe(true);
  expect(words.contains(q("[data-phone-back]"))).toBe(false);
});

describe("the reply field", () => {
  const send = vi.fn();
  function Reply({ start = "", lines = true }: { start?: string; lines?: boolean }) {
    const [text, setText] = useState(start);
    return (
      <Composer value={text} onChange={setText} onSubmit={() => { send(text); setText(""); }} placeholder="답장" disabled={false} sendDisabled={text === ""} lines={lines}
        trail={<button type="button" data-mic="">mic</button>} onStop={() => undefined} input={{ "aria-label": "답장" }} send={{ "data-send": "" }} />
    );
  }
  afterEach(() => send.mockReset());

  it("lights its send only while there is something to send", async () => {
    await render(<Reply start="이대로 올려 주세요" />);
    expect(q("[data-send]").dataset.variant).toBe("default");
    await act(async () => q("[data-send]").click());
    expect(send).toHaveBeenCalledWith("이대로 올려 주세요");
    expect(q("[data-send]").dataset.variant).toBe("secondary");
  });

  it.each([["several lines", true], ["one line", false]])("keeps the cursor under a press on send, stop, the mic and its frame (%s)", async (_name, lines) => {
    await render(<Reply start="글" lines={lines} />);
    // What moves the focus is a mouse press the page did not refuse, as the browser asks it.
    const refused = (on: Element) => !on.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    expect(["[data-send]", "[data-phone-stop]", "[data-mic]", "form", "[data-send] svg"].map((one) => refused(q(one)))).toEqual([true, true, true, true, true]);
    expect(refused(q(lines ? "textarea" : "input"))).toBe(false);
  });

  it("grows by whole lines and stops at four", async () => {
    vi.spyOn(window, "getComputedStyle").mockImplementation(() => ({ lineHeight: `${20}px` }) as CSSStyleDeclaration);
    const tall = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get");
    tall.mockReturnValue(60);
    await render(<Reply start={"가\n나\n다"} />);
    expect(Number.parseFloat(q("textarea").style.height)).toBe(60);
    tall.mockReturnValue(140);
    await unmount();
    document.body.append(container);
    const root = createRoot(container);
    unmount = async () => { await act(async () => root.unmount()); container.remove(); };
    await act(async () => root.render(<Reply start={"가\n나\n다\n라\n마\n바\n사"} />));
    expect(Number.parseFloat(q("textarea").style.height)).toBe(80);
    vi.restoreAllMocks();
  });
});
