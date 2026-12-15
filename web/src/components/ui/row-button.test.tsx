// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import { RowOverlayButton, RowOverlayPress } from "./row-button";

// Operator 2026-12-06: words over a row's overlay that take the pointer back for their hover title (a bot room's
// `답글 n · 1시간 전`, a mission row's gate count) showed the text cursor, so they read as words that open nothing.
it("gives words that press as their row the pointer and the row's hand, and leaves words with no press to the row", async () => {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const opened: string[] = [];
  await act(async () => root.render(
    <div className="relative">
      <RowOverlayButton aria-label="Open" onClick={() => opened.push("row")} />
      <span className="pointer-events-none relative">
        <RowOverlayPress data-press="opens" title="1시간 전" onClick={() => opened.push("words")}>답글 3</RowOverlayPress>
        <RowOverlayPress data-press="still">3단계</RowOverlayPress>
      </span>
    </div>,
  ));
  const opens = container.querySelector<HTMLElement>("[data-press='opens']")!;
  expect(opens.classList).toContain("pointer-events-auto");
  expect(opens.classList).toContain("cursor-pointer");
  await act(async () => opens.click());
  expect(opened).toEqual(["words"]);
  const still = container.querySelector<HTMLElement>("[data-press='still']")!;
  expect(still.classList).not.toContain("pointer-events-auto");
  expect(still.classList).not.toContain("cursor-pointer");
});
