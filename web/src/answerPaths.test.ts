import { beforeEach, describe, expect, it, vi } from "vitest";
import { CHECK_WAIT_MS, CHECKING, clearAnswerPathChecks, findAnswerPaths, MAX_PATHS, MAX_THREAD_FOLDERS, threadPlaces, writtenPaths } from "./answerPaths";
import type { DeskOutput } from "./desk";
import { requestFileBytesWithTotal } from "./fileBytes";
import { hostBridge, type ProbedPath } from "./host";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { clearProbeCache } from "./terminalLinkProvider";

vi.mock("./fileBytes", () => ({ requestFileBytesWithTotal: vi.fn() }));
vi.mock("./host", async (original) => ({ ...(await original<typeof import("./host")>()), hostBridge: vi.fn() }));

/** The spellings `text` writes, as the chips would cover them. */
const spelled = (text: string) => writtenPaths(text).map((one) => [text.slice(one.from, one.to), one.written]);

describe("writtenPaths", () => {
  it("reads a path from a word of prose without its sentence's punctuation or a Korean particle", () => {
    expect(spelled("보고서는 agents/runs/rc9/report.pdf, 바뀐 점은 release-notes.md에 정리했어요.")).toEqual([
      ["agents/runs/rc9/report.pdf", "agents/runs/rc9/report.pdf"],
      ["release-notes.md", "release-notes.md"],
    ]);
  });

  it("takes inline code that holds a path alone as the whole span, and keeps a fenced block and other code as code", () => {
    const text = "Open `web/src/App.tsx:12` then run `pnpm test web/src/a.ts`.\n```sh\ncat web/src/b.ts\n```\nand /tmp/crash.log";
    expect(spelled(text)).toEqual([
      ["`web/src/App.tsx:12`", "web/src/App.tsx"],
      ["/tmp/crash.log", "/tmp/crash.log"],
    ]);
  });

  it("leaves addresses and a Markdown link's target alone", () => {
    expect(spelled("See https://example.com/a.md and [the notes](docs/notes.md).")).toEqual([]);
  });
});

describe("findAnswerPaths", () => {
  const rest = {
    navigator: {
      devices: [{ id: "core", kind: "local" }, { id: "deepbox", kind: "remote" }, { id: "winbox", kind: "remote" }],
      workspaces: [
        { id: "w1", label: "hide", device_id: "core", checkouts: [{ id: "c1", path: "/work/hide", exists: true, tabs: [{ panes: [{ id: "p1", cwd: "/work/hide/web" }] }] }] },
        { id: "w2", device_id: "deepbox", checkouts: [{ id: "c2", path: "/home/me/repo", exists: true, tabs: [{ panes: [{ id: "p2", cwd: "/home/me/repo" }] }] }] },
        { id: "w3", device_id: "winbox", checkouts: [{ id: "c3", path: "C:/src/repo", exists: true, tabs: [{ panes: [{ id: "p3", cwd: "C:/src/repo" }] }] }] },
      ],
    },
  } as unknown as SnapshotRest;
  const files = new Set(["/work/hide/course/materials/part1/deck.html", "/work/hide/web/src/App.tsx", "/home/me/repo/notes.md", "C:/src/repo/out/run.log", "c:/src/repo/README.md", "C:/src/repo/course/materials/part1/deck.html"]);
  const outside: Record<string, ProbedPath> = { "/Users/me/Downloads/crash.log": { real: "/Users/me/Downloads/crash.log", kind: "file" }, "/tmp/link.md": { real: "/work/hide/docs/link.md", kind: "file" }, "/work/hide": { real: "/work/hide", kind: "directory" } };
  const probe = vi.fn(async (paths: string[]) => paths.map((path) => outside[path] ?? null));

  beforeEach(() => {
    clearAnswerPathChecks();
    clearProbeCache();
    probe.mockClear();
    useShellStore.setState({ rest });
    vi.mocked(hostBridge).mockReturnValue({ probePaths: probe } as never);
    vi.mocked(requestFileBytesWithTotal).mockReset().mockImplementation(async (path) => {
      if (!files.has(path)) throw new Error("not_found");
      return { bytes: new Uint8Array([1]), total: 10 };
    });
  });

  it("makes a project's file a project chip, reading a relative path under the session's own folder, and leaves a missing one out", async () => {
    const found = await findAnswerPaths(["src/App.tsx", "src/Gone.tsx"], { device: "core", cwd: "/work/hide/web" }, rest, "core");
    expect([...found]).toEqual([["src/App.tsx", { kind: "project", path: "/work/hide/web/src/App.tsx", device: "core", root: "/work/hide" }]]);
    // The core's own file is read without naming a device, by its first byte only.
    expect(vi.mocked(requestFileBytesWithTotal).mock.calls[0]).toEqual(["/work/hide/web/src/App.tsx", { length: 1 }, null]);
  });

  // Operator decision 2026-12-04: a Hide Bot thread's own words have no folder, so a relative path is read under the
  // projects its sessions went to, in their order, the first that holds the file winning; none holds it, it stays words.
  it("reads a bot thread's relative path under its projects in order, on each project's machine, and leaves one none holds", async () => {
    const folders = [{ device: "deepbox", cwd: "/home/me/repo" }, { device: "core", cwd: "/work/hide/web" }];
    const found = await findAnswerPaths(["src/App.tsx", "notes.md", "gone.md", "/home/me/repo/notes.md"], { device: "core", cwd: null, folders }, rest, "core");
    expect(Object.fromEntries(found)).toEqual({
      "src/App.tsx": { kind: "project", path: "/work/hide/web/src/App.tsx", device: "core", root: "/work/hide" },
      "notes.md": { kind: "project", path: "/home/me/repo/notes.md", device: "deepbox", root: "/home/me/repo" },
    });
  });

  // Operator's install 2026-12-04: a thread that started no session, whose bot opened
  // /work/hide/course/materials/part1/deck.html (a plain folder inside the checkout /work/hide) and wrote
  // `materials/part1/deck.html`, relative to where it worked: the thread lists that checkout's project, and the path is a chip.
  // The View is on Hide Bot's desk, so the core names the desk's key as its checkout (`view_output`), not a folder.
  it("reads a bot's relative path under the folders of a file it opened in the thread, and lists that file's project", async () => {
    const opened: DeskOutput = { id: "d1", kind: "page", label: "deck.html", thumb: null, seen: true, pr_state: null, device_id: "core", checkout: "hide:desk", path: "/work/hide/course/materials/part1/deck.html", url: null };
    const places = threadPlaces(rest, [], [opened]);
    expect(places.projects).toEqual([{ id: "w1", label: "hide" }]);
    expect(places.folders.map((folder) => folder.cwd)).toEqual(["/work/hide/course/materials/part1", "/work/hide/course/materials", "/work/hide/course", "/work/hide"]);
    const found = await findAnswerPaths(["materials/part1/deck.html", "materials/gone.html"], { device: "core", cwd: null, folders: places.folders }, rest, "core");
    expect([...found]).toEqual([["materials/part1/deck.html", { kind: "project", path: "/work/hide/course/materials/part1/deck.html", device: "core", root: "/work/hide" }]]);
  });

  // Review of #3532: a Windows path is held by its checkout in either case (`pathBelow`, the rule the root was found by),
  // so a file the bot opened as c:/src/repo/... under the checkout C:/src/repo still gives the folders between, each
  // spelled from the root as registered, and the bot's relative path is read under them.
  it("gives a Windows file opened in another case than its checkout the folders between it and the root", async () => {
    const opened: DeskOutput = { id: "d4", kind: "page", label: "deck.html", thumb: null, seen: true, pr_state: null, device_id: "winbox", checkout: "hide:desk", path: "c:/src/repo/course/materials/part1/deck.html", url: null };
    const places = threadPlaces(rest, [], [opened]);
    expect(places.folders).toEqual(["C:/src/repo/course/materials/part1", "C:/src/repo/course/materials", "C:/src/repo/course", "C:/src/repo"].map((cwd) => ({ device: "winbox", cwd })));
    const found = await findAnswerPaths(["materials/part1/deck.html"], { device: "core", cwd: null, folders: places.folders }, rest, "core");
    expect([...found]).toEqual([["materials/part1/deck.html", { kind: "project", path: "C:/src/repo/course/materials/part1/deck.html", device: "winbox", root: "C:/src/repo" }]]);
  });

  // Review of #3532: the folder cap keeps every checkout root before any folder between a file and its root, so a file
  // opened deep inside a checkout never pushes a root out, and a path that is not absolute adds nothing.
  it("keeps every checkout root when a deep file fills the folder cap, and skips a View with no absolute path", () => {
    const deep: DeskOutput = { id: "d2", kind: "doc", label: "x.md", thumb: null, seen: true, pr_state: null, device_id: "core", checkout: "hide:desk/thread/10", path: "/work/hide/a/b/c/d/e/f/g/h/i/x.md", url: null };
    const loose: DeskOutput = { ...deep, id: "d3", checkout: null, path: "relative/x.md" };
    const places = threadPlaces(rest, [{ id: "w2", label: "repo" }], [deep, loose]);
    expect(places.folders).toHaveLength(MAX_THREAD_FOLDERS);
    expect(places.folders[0]!.cwd).toBe("/work/hide/a/b/c/d/e/f/g/h/i");
    expect(places.folders).toContainEqual({ device: "core", cwd: "/work/hide" });
    expect(places.folders).toContainEqual({ device: "deepbox", cwd: "/home/me/repo" });
  });

  it("makes a file of this computer outside every project an outside chip, and one a symlink leads into a project that project's file", async () => {
    const found = await findAnswerPaths(["/Users/me/Downloads/crash.log", "/tmp/link.md", "/nowhere/x.log"], { device: "core", cwd: null }, rest, "core");
    expect(Object.fromEntries(found)).toEqual({
      "/Users/me/Downloads/crash.log": { kind: "outside", path: "/Users/me/Downloads/crash.log", folder: false },
      "/tmp/link.md": { kind: "project", path: "/work/hide/docs/link.md", device: "core", root: "/work/hide" },
    });
  });

  it("reads a connected device's project file on that device, and leaves its outside paths as words, since this computer cannot show them", async () => {
    const found = await findAnswerPaths(["notes.md", "/Users/me/Downloads/crash.log"], { device: "deepbox", cwd: "/home/me/repo" }, rest, "core");
    expect([...found]).toEqual([["notes.md", { kind: "project", path: "/home/me/repo/notes.md", device: "deepbox", root: "/home/me/repo" }]]);
    expect(vi.mocked(requestFileBytesWithTotal).mock.calls[0]).toEqual(["/home/me/repo/notes.md", { length: 1 }, { device: "deepbox", root: "/home/me/repo" }]);
    expect(probe).not.toHaveBeenCalled();
  });

  it("reads a Windows session's backslashes and either case of its drive letter under that session's project", async () => {
    const found = await findAnswerPaths(["out\\run.log", "c:/src/repo/README.md"], { device: "winbox", cwd: "C:/src/repo" }, rest, "core");
    expect(Object.fromEntries(found)).toEqual({
      "out\\run.log": { kind: "project", path: "C:/src/repo/out/run.log", device: "winbox", root: "C:/src/repo" },
      "c:/src/repo/README.md": { kind: "project", path: "c:/src/repo/README.md", device: "winbox", root: "C:/src/repo" },
    });
  });

  it("reads each file once however many answers name it, at most four at once, and counts a read nothing answers as no file", async () => {
    vi.useFakeTimers();
    try {
      const held: { path: string; answer: (ok: boolean) => void }[] = [];
      vi.mocked(requestFileBytesWithTotal).mockImplementation((path) => new Promise((resolve, reject) => {
        held.push({ path, answer: (ok) => (ok ? resolve({ bytes: new Uint8Array([1]), total: 1 }) : reject(new Error("not_found"))) });
      }));
      const written = ["a.md", "b.md", "c.md", "d.md", "e.md", "quiet.md"];
      const place = { device: "core", cwd: "/work/hide" };
      // Two answers naming the same six files, as a conversation on screen does.
      const first = findAnswerPaths(written, place, rest, "core");
      const second = findAnswerPaths(written, place, rest, "core");
      await vi.advanceTimersByTimeAsync(0);
      expect(held).toHaveLength(CHECKING);
      for (const read of held.slice(0, CHECKING)) if (read.path !== "/work/hide/quiet.md") read.answer(true);
      await vi.advanceTimersByTimeAsync(0);
      for (const read of held.slice(CHECKING)) if (read.path !== "/work/hide/quiet.md") read.answer(true);
      await vi.advanceTimersByTimeAsync(CHECK_WAIT_MS);
      const [one, two] = await Promise.all([first, second]);
      expect(held.map((read) => read.path).sort()).toEqual(written.map((name) => `/work/hide/${name}`).sort());
      expect([...one.keys()].sort()).toEqual(["a.md", "b.md", "c.md", "d.md", "e.md"]);
      expect([...two.keys()].sort()).toEqual([...one.keys()].sort());
    } finally {
      vi.useRealTimers();
    }
  });

  it("looks up at most 32 paths in one answer", async () => {
    const many = Array.from({ length: MAX_PATHS + 8 }, (_, index) => `/nowhere/${index}.log`);
    await findAnswerPaths(many, { device: "core", cwd: null }, rest, "core");
    expect(probe.mock.calls.flatMap(([paths]) => paths)).toHaveLength(MAX_PATHS);
  });
});
