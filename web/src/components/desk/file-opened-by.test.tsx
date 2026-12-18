// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "../../actions";
import type { DeskGlanceFile, DeskThreadRow, DeskThreadsSection } from "../../snapshot";
import { useShellStore } from "../../store";
import { FileOpenedBy } from "./file-opened-by";

// mission-168, frame 3 and design.md Settled 5: under a bot room's file head, the thread of the room's bot that opened
// the file and when, from the core's record of Views, with `스레드로 ›` opening that thread in the 스레드 tab.

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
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
  await act(async () => root.render(node));
}

const row = { number: 31, title: "Trailer cut", mark: "done", mark_read: false } as DeskThreadRow;
const file = (over: Partial<DeskGlanceFile>): DeskGlanceFile => ({ id: "v1", kind: "doc", label: "plan.md", thumb: null, seen: true, pr_state: null, device_id: "win", checkout: "C:/work/hide-app", path: "C:/work/hide-app/docs/plan.md", url: null, pane_id: null, thread: 31, bot: "hide", opened_at_unix_ms: Date.now() - 12 * 60_000, ...over });

it("names the thread that opened the file and when, its path read in any spelling, and opens that thread from 스레드로", async () => {
  const openDeskThread = vi.fn();
  useShellStore.setState({ deskThreads: { rows: [row], live_rows: [], bots: [] } as unknown as DeskThreadsSection, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file({})] } } });
  await render(<FileOpenedBy device="win" path={"c:\\work\\hide-app\\docs\\plan.md"} actions={{ openDeskThread } as unknown as Actions} />);
  const line = document.querySelector("[data-desk-file-opened-by='31']")!;
  expect(line.textContent).toBe("#31 Trailer cut opened it 12 min. agoTo the thread");
  await act(async () => line.querySelector<HTMLElement>("[data-desk-file-to-thread='31']")!.click());
  expect(openDeskThread).toHaveBeenCalledWith(31, "hide");
});

it("stands nothing for a file no thread of the room's bot opened", async () => {
  useShellStore.setState({ deskThreads: { rows: [row], live_rows: [], bots: [] } as unknown as DeskThreadsSection, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file({ bot: "other" }), file({ id: "v2", path: "C:/work/hide-app/docs/other.md" })] } } });
  await render(<FileOpenedBy device="win" path="C:/work/hide-app/docs/plan.md" actions={{} as Actions} />);
  expect(document.querySelector("[data-desk-file-opened-by]")).toBeNull();
});
