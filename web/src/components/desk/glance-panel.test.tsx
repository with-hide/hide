// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { GlanceCrumb, GlancePanel } from "./glance-panel";

// mission-168 (Doop frame 17, option A; inventory B21): 개요 stands what goes on now, the next automation and the talk
// from outside in that order, parted by space, and the `최근 7일` row at its foot; projects and files are the 파일 tab's,
// and there is no missions part, no sessions part and no recent threads.

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});
async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
}

it("stands what goes on now, the next automation and the talk from outside in that order, and the week at its foot", async () => {
  await render(<GlancePanel now={<div data-test-part="now" />} automation={<div data-test-part="automation" />} outside={<div data-test-part="outside" />} week={<div data-test-part="week" />} />);
  const scroll = document.querySelector("[data-desk-glance-scroll]")!;
  expect([...scroll.querySelectorAll<HTMLElement>("[data-test-part]")].map((one) => one.dataset.testPart)).toEqual(["now", "automation", "outside"]);
  expect(document.querySelector("[data-desk-glance-foot] [data-test-part='week']")).not.toBeNull();
  for (const gone of ["projects", "files", "missions", "sessions"]) expect(document.querySelector(`[data-desk-glance-part='${gone}']`)).toBeNull();
});

it("goes back to what stood before with `‹ <back>`, 개요 unless said", async () => {
  const back = vi.fn();
  await render(<><GlanceCrumb title="최근 7일" onBack={back} /><GlanceCrumb title="새 댓글 확인" back="Automations" onBack={back} /></>);
  const crumbs = [...document.querySelectorAll<HTMLElement>("[data-desk-glance-crumb]")];
  expect(crumbs.map((one) => one.textContent)).toEqual(["Overview최근 7일", "Automations새 댓글 확인"]);
  expect(crumbs.map((one) => one.getAttribute("aria-label"))).toEqual(["Back to Overview", "Back to Automations"]);
  await act(async () => crumbs[1]!.querySelector<HTMLElement>("[data-desk-glance-back]")!.click());
  expect(back).toHaveBeenCalledTimes(1);
});
