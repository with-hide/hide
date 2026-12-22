// @vitest-environment jsdom
// A test vitest gave up on ends alone (`unit-runner.ts`, with-hide/hide#4137): the next one draws, and what was left of the first
// never runs into it.
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, beforeAll, expect, test, vi } from "vitest";

const after: string[] = [];
let letGo: () => void = () => undefined;
const held = new Promise<void>((resolve) => { letGo = resolve; });

beforeAll(() => { vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true); });
afterAll(() => { vi.unstubAllGlobals(); });

test.fails("runs out of time inside an act() that stands in another", { timeout: 50 }, async () => { // wait-ok: the test's own time running out, which is what it is for
  await act(async () => {
    await act(() => held);
    after.push("the act() around it went on");
  });
  after.push("the test went on");
});

test("draws in the next test, which hears nothing more of the one that ran out", async () => {
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(createElement("p", null, "drawn")));
  expect(container.textContent).toBe("drawn");
  letGo();
  await act(async () => { await held; });
  expect(after).toEqual([]);
  await act(async () => root.unmount());
  expect(container.textContent).toBe("");
});
