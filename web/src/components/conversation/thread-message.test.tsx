// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MessageAside, ThreadMessage } from "./thread-message";

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(node));
  return host.firstElementChild as HTMLElement;
}

const face = <span data-face="bot">B</span>;
const message = (size: "phone" | undefined, grouped = false) => (
  <ThreadMessage face={face} name="Deploy" at={null} grouped={grouped} ends size={size}>
    <p data-words="true">Done.</p>
  </ThreadMessage>
);

it("draws the desktop's message on a face column beside the name and the words", async () => {
  const shown = await render(message(undefined));
  expect(shown.className).toContain("grid-cols-[var(--size-control)_1fr]");
  const column = shown.querySelector('[data-message-face="column"]')!;
  expect(column.parentElement).toBe(shown);
  expect(column.querySelector("[data-face]")).not.toBeNull();
  // The head and the words stand in the second column; the head holds no face.
  const head = shown.querySelector("[data-desk-message-head]")!;
  expect(head.querySelector("[data-face]")).toBeNull();
  expect(head.querySelector("b")!.className).toContain("text-body");
  expect(head.parentElement).toBe(shown.querySelector("[data-words]")!.parentElement);
  expect(head.parentElement!.parentElement).toBe(shown);
});

it("draws the phone's message with the face beside the name on the head row, no face column, and a narrower list step", async () => {
  const shown = await render(message("phone"));
  expect(shown.className).not.toContain("grid-cols-");
  expect(shown.className).toContain("px-lg");
  expect(shown.className).toContain("[--md-list-step:");
  expect(shown.querySelector('[data-message-face="column"]')).toBeNull();
  const head = shown.querySelector("[data-desk-message-head]")!;
  expect(head.parentElement).toBe(shown);
  expect(head.querySelector('[data-message-face="head"] [data-face]')).not.toBeNull();
  // The desktop's face a step larger (operator 2026-12-11: every face drawn at --size-control takes --size-control-lg there,
  // nothing scales it) and the name in the phone's own size, centred on the row.
  const face = head.querySelector('[data-message-face="head"]')!.className;
  expect(face).toContain("[--size-control:var(--size-control-lg)]");
  expect(face).not.toMatch(/scale-/);
  expect(head.className).toContain("items-center");
  expect(head.querySelector("b")!.className).toContain("text-mobile-message-name");
  // The words stand at the message's own inset, beside nothing.
  expect(shown.querySelector("[data-words]")!.parentElement).toBe(shown);
});

it("starts a grouped phone message's words at the same inset, with no face or head", async () => {
  const shown = await render(message("phone", true));
  expect(shown.querySelector("[data-desk-message-head]")).toBeNull();
  expect(shown.querySelector("[data-face]")).toBeNull();
  expect(shown.querySelector("[data-words]")!.parentElement).toBe(shown);
});

it("stands an aside in the face column's place on the desktop and at the message inset on the phone", async () => {
  const desktop = await render(<MessageAside><p data-words="true">aside</p></MessageAside>);
  expect(desktop.className).toContain("grid-cols-[var(--size-control)_1fr]");
  expect(desktop.children).toHaveLength(2);
  const phone = await render(<MessageAside size="phone"><p data-words="true">aside</p></MessageAside>);
  expect(phone.className).not.toContain("grid-cols-");
  expect(phone.querySelector("[data-words]")!.parentElement).toBe(phone);
});
