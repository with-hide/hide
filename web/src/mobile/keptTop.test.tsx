// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useKeptTop } from "./keptTop";

function List({ whole }: { whole: boolean }) {
  const ref = useKeptTop<HTMLUListElement>("list", { whole });
  return <div data-phone-scroller=""><ul ref={ref} /></div>;
}

const container = document.createElement("div");
let root = createRoot(container);
const render = (whole: boolean) => act(async () => root.render(<List whole={whole} />));

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

// The scroll's own event comes a frame later than a drawing may, which no browser test can hold still.
it("leaves a list where the person scrolled it when it is drawn again before their scroll was told", async () => {
  await render(false);
  const scroller = container.querySelector("[data-phone-scroller]")!;
  Object.defineProperties(scroller, { scrollHeight: { value: 9000 }, clientHeight: { value: 800 } });
  scroller.scrollTop = 2000;
  await render(false);
  expect(scroller.scrollTop).toBe(2000);
  // The other computer's rows come, and nothing brings it back.
  await render(true);
  expect(scroller.scrollTop).toBe(2000);
});
