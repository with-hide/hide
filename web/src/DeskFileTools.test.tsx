// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { DeskFileTools } from "./Editor";

// mission-168, frame 3: a bot room's file head copies the file's path, and opens it in another app only while the file
// is on this computer in the desktop app.

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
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

it("copies the file's path, and hands a file of this computer to another app", async () => {
  const copyText = vi.fn(async () => true);
  const openInApp = vi.fn();
  const actions = { copyText, openInApp } as unknown as Actions;
  await render(<DeskFileTools path="C:/work/hide-app/docs/plan.md" here actions={actions} />);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-file-copy]")!.click());
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-file-app]")!.click());
  expect([copyText.mock.calls, openInApp.mock.calls]).toEqual([[["C:/work/hide-app/docs/plan.md", "file path"]], [["C:/work/hide-app/docs/plan.md"]]]);
  await act(async () => mounted.pop()!.unmount());
  await render(<DeskFileTools path="/home/me/a.md" here={false} actions={actions} />);
  expect(document.body.querySelector("[data-desk-file-copy]")).not.toBeNull();
  expect(document.body.querySelector("[data-desk-file-app]"), "another machine's file has no app here").toBeNull();
});
