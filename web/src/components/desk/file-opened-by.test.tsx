// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "../../actions";
import type { DeskGlanceFile, DeskThreadRow, DeskThreadsSection } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { TooltipProvider } from "../ui/tooltip";
import { FileOpenedBy } from "./file-opened-by";
import { clientI18n } from "../../i18n/translator";

// mission-168, frame 3 and design.md Settled 5: on a bot room's file path row, the thread of the room's bot that
// opened the file as `#31 ›`, its hint saying when from the core's record of Views, a press opening it in the 스레드 tab.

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
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
}

const row = { number: 31, title: "Trailer cut", mark: "done", mark_read: false } as DeskThreadRow;
const file = (over: Partial<DeskGlanceFile>): DeskGlanceFile => ({ id: "v1", kind: "doc", label: "plan.md", thumb: null, seen: true, pr_state: null, device_id: "win", checkout: "C:/work/hide-app", path: "C:/work/hide-app/docs/plan.md", url: null, pane_id: null, thread: 31, bot: "hide", opened_at_unix_ms: Date.now() - 12 * 60_000, ...over });

it("names the thread that opened the file and when, its path read in any spelling, and opens that thread from its number", async () => {
  const openDeskThread = vi.fn();
  useShellStore.setState({ deskThreads: { rows: [row], live_rows: [], bots: [] } as unknown as DeskThreadsSection, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file({})], bot_files_more: {} } } });
  await render(<FileOpenedBy device="win" path={"c:\\work\\hide-app\\docs\\plan.md"} actions={{ openDeskThread } as unknown as Actions} />);
  const chip = document.querySelector<HTMLElement>("[data-desk-file-opened-by='31']")!;
  expect(chip.textContent).toBe("#31");
  expect(chip.getAttribute("aria-label")).toBe("#31 Trailer cut opened it 12 min. ago · To the thread");
  await act(async () => chip.click());
  expect(openDeskThread).toHaveBeenCalledWith(31, "hide");
});

it("stands nothing beside the thread that opened the file, and its number beside another thread", async () => {
  const room = useUiStore.getState().deskRoom;
  useShellStore.setState({ deskThreads: { rows: [row], live_rows: [], bots: [] } as unknown as DeskThreadsSection, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file({})], bot_files_more: {} } } });
  await render(<FileOpenedBy device="win" path="C:/work/hide-app/docs/plan.md" actions={{} as Actions} />);
  try {
    await act(async () => useUiStore.setState({ deskRoom: { ...room, thread: 31 } }));
    expect(document.querySelector("[data-desk-file-opened-by]")).toBeNull();
    await act(async () => useUiStore.setState({ deskRoom: { ...room, thread: 7 } }));
    expect(document.querySelector("[data-desk-file-opened-by='31']")).not.toBeNull();
  } finally {
    await act(async () => useUiStore.setState({ deskRoom: room }));
  }
});

it("stands nothing for a file no thread of the room's bot opened", async () => {
  useShellStore.setState({ deskThreads: { rows: [row], live_rows: [], bots: [] } as unknown as DeskThreadsSection, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file({ bot: "other" }), file({ id: "v2", path: "C:/work/hide-app/docs/other.md" })], bot_files_more: {} } } });
  await render(<FileOpenedBy device="win" path="C:/work/hide-app/docs/plan.md" actions={{} as Actions} />);
  expect(document.querySelector("[data-desk-file-opened-by]")).toBeNull();
});

// Scenario S10 (fix-1): a file a thread opened under a minute ago read `방금에 엶`; the line says `방금 엶` then, and
// `12분 전에 엶` after, in every language without a particle or a capital stranded mid-sentence.
it("says a file was opened just now apart from minutes ago, in every interface language", async () => {
  const words = { en: ["#31 예고편 만들기 opened it just now", "#31 예고편 만들기 opened it 12 min. ago"], ko: ["#31 예고편 만들기가 방금 엶", "#31 예고편 만들기가 12분 전에 엶"], "zh-CN": ["#31 예고편 만들기 刚刚打开", "#31 예고편 만들기 12分钟前打开"], ja: ["#31 예고편 만들기がたった今開きました", "#31 예고편 만들기が12 分前に開きました"] };
  const NOW = Date.UTC(2026, 11, 19, 3, 0, 0);
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
  try {
    for (const [language, [now, before]] of Object.entries(words)) {
      await act(async () => { await clientI18n.changeLanguage(language); });
      for (const [ago, said] of [[59_999, now], [12 * 60_000, before]] as const) {
        useShellStore.setState({ deskThreads: { rows: [{ ...row, title: "예고편 만들기" }], live_rows: [], bots: [] } as unknown as DeskThreadsSection, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file({ opened_at_unix_ms: NOW - ago })], bot_files_more: {} } } });
        await render(<FileOpenedBy device="win" path="C:/work/hide-app/docs/plan.md" actions={{} as Actions} />);
        const chip = document.querySelector("[data-desk-file-opened-by='31']")!;
        expect(chip.getAttribute("aria-label")?.split(" · ")[0], `${language} ${ago}`).toBe(said);
        for (const root of mounted) await act(async () => root.unmount());
        mounted = [];
        document.body.innerHTML = "";
      }
    }
  } finally {
    vi.useRealTimers();
    await act(async () => { await clientI18n.changeLanguage("en"); });
  }
});
