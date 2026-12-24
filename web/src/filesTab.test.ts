import { describe, expect, it } from "vitest";
import type { DeskJob } from "./desk";
import { conversationUnseen, fileOpener, madeFiles, madeMarks, nameParts, projectCrumbs, roomLooks } from "./filesTab";
import { wireKey } from "./terminalLinks";
import type { DeskGlanceFile, DeskJobsSection } from "./snapshot";

const NO_JOBS: DeskJobsSection = { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } };
const file = (over: Partial<DeskGlanceFile>): DeskGlanceFile => ({ id: "v", kind: "doc", label: "a.md", thumb: null, seen: true, pr_state: null, device_id: "mac", checkout: "/repo", path: "/repo/a.md", url: null, pane_id: null, thread: 31, bot: "hide", opened_at_unix_ms: 1000, ...over });

// mission-168, frames 3 and 22 (design.md 파일 tab, Settled 5): what the 파일 tab reads of the core's record of Views.
describe("the 파일 tab's record of what threads opened", () => {
  it("lists the files the bot's threads opened, each once, leaving out its lasting conversation's and another bot's", () => {
    const files = [
      file({ id: "1", path: "/repo/a.md", thread: 31 }),
      file({ id: "2", path: "/repo/a.md", thread: 27, seen: false }),
      file({ id: "3", path: "/repo/b.md", thread: 9 }),
      file({ id: "4", path: "/repo/c.md", thread: 31, bot: "other" }),
      file({ id: "5", path: "/repo/d.md", thread: null }),
    ];
    expect(madeFiles(files, "hide", 9, NO_JOBS).map((one) => [one.id, one.thread, one.seen])).toEqual([["1", 31, false]]);
  });

  // Operator decision 2026-12-20: 파일's 볼 것 lists the conversation's opens too, not looked at first, and the 파일 tab
  // is marked while the conversation's are not looked at.
  it("lists everything the bot opened as 볼 것, its conversation's as null, not looked at first, then newest", () => {
    const files = [
      file({ id: "1", path: "/repo/a.md", thread: 31, opened_at_unix_ms: 30 }),
      file({ id: "2", path: "/repo/b.md", thread: 9, opened_at_unix_ms: 20 }),
      file({ id: "3", path: "/repo/c.md", thread: 27, opened_at_unix_ms: 10, seen: false }),
      file({ id: "4", path: "/repo/d.md", thread: 31, bot: "other" }),
    ];
    const looks = roomLooks(files, "hide", 9, NO_JOBS);
    expect(looks.map((one) => [one.id, one.thread, one.seen])).toEqual([["3", 27, false], ["1", 31, true], ["2", null, true]]);
    expect(conversationUnseen(looks), "only a thread's is unseen").toBe(false);
    expect(conversationUnseen(roomLooks([...files, file({ id: "5", path: "/repo/e.md", thread: 9, seen: false })], "hide", 9, NO_JOBS))).toBe(true);
  });

  it("names the thread of a View a thread's session opened by that session's card, a mission's worker's too", () => {
    const card = (pane: string, thread: number) => ({ pane_id: pane, thread, bot: "hide" }) as unknown as DeskJob;
    const jobs = { ...NO_JOBS, jobs: [card("p1", 40)], workers: [card("w1", 41)] };
    const files = [file({ id: "1", path: "/repo/a.md", thread: null, pane_id: "p1" }), file({ id: "2", path: "/repo/b.md", thread: null, pane_id: "w1" }), file({ id: "3", path: "/repo/c.md", thread: null, pane_id: "gone" })];
    expect(madeFiles(files, "hide", null, jobs).map((one) => [one.id, one.thread])).toEqual([["1", 40], ["2", 41]]);
  });

  it("marks a tree's file with the thread that opened it, on Unix and on Windows, whatever slash or case the path is spelled in", () => {
    const made = madeFiles([
      file({ id: "1", path: "/repo/기획/구성안.md", thread: 31 }),
      file({ id: "2", device_id: "win", checkout: "C:/Users/me/hide-app", path: "C:/Users/me/hide-app/docs/plan.md", thread: 30 }),
      file({ id: "3", device_id: "mac", checkout: "/other", path: "/other/x.md", thread: 20 }),
    ], "hide", null, NO_JOBS);
    const mac = madeMarks(made, "mac", "/repo");
    expect([mac("/repo/기획/구성안.md"), mac("/repo/기획/자막.md"), mac("/other/x.md")]).toEqual(["#31", null, null]);
    const win = madeMarks(made, "win", "c:\\Users\\me\\hide-app");
    expect([win("C:\\Users\\me\\hide-app\\docs\\plan.md"), win("c:/users/me/hide-app/docs/plan.md"), win("C:/Users/me/hide-app/docs/other.md")]).toEqual(["#30", "#30", null]);
    // A Unix path keeps its case: two files apart by case are two files.
    expect(mac("/Repo/기획/구성안.md")).toBeNull();
    expect(wireKey("/Repo/A.md")).toBe("/Repo/A.md");
  });

  it("names the newest thread that opened a file, and none for a file no thread opened", () => {
    // The core lists an unread View first: an older unread open of a file comes before its newer read one.
    const made = madeFiles([file({ id: "1", thread: 20, opened_at_unix_ms: 10, seen: false }), file({ id: "2", thread: 31, opened_at_unix_ms: 20 })], "hide", null, NO_JOBS);
    expect(made.map((one) => [one.thread, one.seen])).toEqual([[31, false]]);
    expect(fileOpener(made, "mac", "/repo/a.md")).toEqual({ thread: 31, at: 20 });
    expect(madeMarks(made, "mac", "/repo")("/repo/a.md")).toBe("#31");
    // A Windows file spelled two ways is one file.
    const windows = madeFiles([file({ id: "1", device_id: "win", path: "C:/w/a.md", thread: 20, opened_at_unix_ms: 30 }), file({ id: "2", device_id: "win", path: "c:\\w\\A.md", thread: 31, opened_at_unix_ms: 20 })], "hide", null, NO_JOBS);
    expect(windows.map((one) => one.thread)).toEqual([20]);
    expect(fileOpener(made, "mac", "/repo/none.md")).toBeNull();
    expect(fileOpener(made, "win", "/repo/a.md"), "another machine's file of the same path").toBeNull();
  });

  it("reads a file's path from its project's name, on Unix and on Windows, and leaves a path outside the project whole", () => {
    expect(projectCrumbs("video-studio", "/work/video-studio", "/work/video-studio/기획/구성안.md")).toBe("video-studio › 기획 › 구성안.md");
    expect(projectCrumbs("video-studio", "/work/video-studio/", "/work/video-studio/a.md")).toBe("video-studio › a.md");
    expect(projectCrumbs("hide-app", "C:/Users/me/hide-app", "c:\\Users\\me\\hide-app\\docs\\plan.md")).toBe("hide-app › docs › plan.md");
    expect(projectCrumbs("hide-app", "C:\\Users\\me\\hide-app", "C:/Users/me/hide-app/docs/plan.md")).toBe("hide-app › docs › plan.md");
    expect(projectCrumbs("video-studio", "/work/video-studio", "/work/video-studio-2/a.md")).toBe("/work/video-studio-2/a.md");
  });
});

describe("a made file's name cut in the middle", () => {
  it("keeps an extension and the eight characters before it, so four screenshots of one day read apart", () => {
    expect(nameParts("CleanShot 2026-12-18 at 04.12.png")).toEqual({ head: "CleanShot 2026-12-18 ", tail: "at 04.12.png" });
    expect(nameParts("a.md")).toEqual({ head: "", tail: "a.md" });
  });

  it("keeps the last eight characters of a title or an address, whose dots are no extension", () => {
    expect(nameParts("1. 출시 전 점검 체크리스트")).toEqual({ head: "1. 출시 전 ", tail: "점검 체크리스트" });
    expect(nameParts("v2.1 배포 가이드 전체 정리")).toEqual({ head: "v2.1 배포 가", tail: "이드 전체 정리" });
    expect(nameParts("docs.withhide.dev/guide/bot-rooms")).toEqual({ head: "docs.withhide.dev/guide/b", tail: "ot-rooms" });
    expect(nameParts("README")).toEqual({ head: "", tail: "README" });
  });
});
