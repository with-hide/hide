import { describe, expect, it } from "vitest";
import { byMachine, guestFoldInFront, guestHead, guestPaneRefuses, guestPanes, guestPlaces, guestsOutside, guestTabs, isGuestPaneId, NO_CHECKOUT_ROWS, peerCount, peerMachines, peerOrder, peerRows } from "./guestWork";
import type { SnapshotRest, Workspace } from "./snapshot";

const KEY = "cd".repeat(32);
const TERMINAL = (branch: string) => `터미널 · ${branch}`;

function project(id: string, path: string): Workspace {
  return { id, label: id, path, device_id: "local", checkouts: [{ id: `${id}-main`, path }] } as unknown as Workspace;
}

function rest(panes: { pane: string; folder?: string; name?: string; branch?: string; mark?: string; agent?: string; since?: number }[]): SnapshotRest {
  return {
    navigator: {
      peers: [{ key: KEY, device_id: "macbook", name: "MacBook Air", connected: false }],
      guest_panes: [{ device_id: "macbook", key: KEY, panes: panes.map((pane) => ({ id: `guest:macbook:pane:${pane.pane}`, pane: pane.pane, since_unix_ms: pane.since ?? 1, folder: pane.folder, name: pane.name, branch: pane.branch, mark: pane.mark, agent: pane.agent })) }],
    },
  } as SnapshotRest;
}

describe("another machine's work on this computer (PRD device-connect-iroh B10, B68)", () => {
  it("names a pane by its folder and its machine's letters, whether or not that machine is connected", () => {
    const [pane] = guestPanes(rest([{ pane: "w1:p1", folder: "/work/shop-api" }]), [], TERMINAL);
    expect(pane).toMatchObject({ id: "guest:macbook:pane:w1:p1", machine: "MacBook Air", mark: "MA", label: "shop-api", folder: "/work/shop-api", projectId: null });
    // A pane whose node said no folder goes by its own id there.
    expect(guestPanes(rest([{ pane: "w1:p2" }]), [], TERMINAL)[0]).toMatchObject({ label: "w1:p2", folder: null });
  });

  it("names a pane by the name its machine told, its folder only when it told none (B10)", () => {
    const panes = guestPanes(rest([{ pane: "w1:p1", folder: "/work/shop-api", name: "로그인 고치기" }, { pane: "w1:p2", folder: "/work/shop-api" }]), [], TERMINAL);
    expect(panes.map((pane) => [pane.label, pane.folder])).toEqual([["로그인 고치기", "/work/shop-api"], ["shop-api", "/work/shop-api"]]);
  });

  it("names a plain terminal by its branch, and marks each row as its machine draws it (B10)", () => {
    const panes = guestPanes(rest([
      { pane: "w1:p1", folder: "/work/hide", name: "hide 배치 PR 처리", branch: "main", mark: "going" },
      { pane: "w1:p2", folder: "/work/hide", branch: "m75-relay", mark: "quiet" },
      // A mark a later build draws is none here; a blank branch is no branch.
      { pane: "w1:p3", folder: "/work/hide", branch: " ", mark: "sparkle" },
    ]), [project("hide", "/work/hide")], TERMINAL);
    expect(panes.map((pane) => [pane.label, pane.status, pane.project])).toEqual([
      ["hide 배치 PR 처리", "going", "hide"],
      ["터미널 · m75-relay", "quiet", "hide"],
      ["hide", null, "hide"],
    ]);
  });

  it("shows an earlier build's list, which tells no branch, mark or agent, by its names and folders without a mark or logo", () => {
    const panes = guestPanes(rest([{ pane: "w1:p1", folder: "/work/hide", name: "로그인 고치기" }, { pane: "w1:p2", folder: "/work/hide" }]), [], TERMINAL);
    expect(panes.map((pane) => [pane.label, pane.status, pane.agent])).toEqual([["로그인 고치기", null, null], ["hide", null, null]]);
  });

  it("carries the agent its machine says runs in a pane, for the row's logo, and none for a plain terminal (B10)", () => {
    const panes = guestPanes(rest([{ pane: "w1:p1", folder: "/work/hide", name: "로그인 고치기", agent: "codex" }, { pane: "w1:p2", folder: "/work/hide", branch: "main", agent: " " }]), [], TERMINAL);
    expect(panes.map((pane) => [pane.label, pane.agent])).toEqual([["로그인 고치기", "codex"], ["터미널 · main", null]]);
  });

  it("stands a pane under this computer's project that holds its folder, and under its machine's name otherwise", () => {
    const projects = [project("shop", "/work/shop-api"), project("shop-web", "/work/shop-api/web"), project("other", "/work/shop")];
    const panes = guestPanes(rest([{ pane: "w1:p1", folder: "/work/shop-api/web/src" }, { pane: "w1:p2", folder: "/work/shop-api" }, { pane: "w1:p3", folder: "/scratch/try", since: 0 }, { pane: "w1:p4", folder: "/work/shop-api-2" }]), projects, TERMINAL);
    const placed = Object.fromEntries(panes.map((pane) => [pane.label, pane.projectId]));
    // The longest checkout that holds the folder is its project; a folder beside one is in none.
    expect(placed).toEqual({ src: "shop-web", "shop-api": "shop", try: null, "shop-api-2": null });
    // One head per machine names it once, with its letters.
    expect(byMachine(panes.filter((pane) => pane.projectId === null))).toEqual([{ deviceId: "macbook", machine: "MacBook Air", mark: "MA", panes: [expect.objectContaining({ label: "try" }), expect.objectContaining({ label: "shop-api-2" })] }]);
    // A tab strip holds the same machine's panes of the same place.
    const loose = panes.find((pane) => pane.label === "try")!;
    expect(guestTabs(panes, loose).map((pane) => pane.label)).toEqual(["try", "shop-api-2"]);
  });

  it("keeps a project's panes inside it: under the checkout row that holds them, at its end when the project's row stands for that checkout, and hidden with a fold (operator review 2026-11-25)", () => {
    const modakbul = { id: "modakbul", label: "modakbul", path: "/work/modakbul", device_id: "local", checkouts: [{ id: "main", path: "/work/modakbul" }, { id: "login", path: "/work/modakbul/.worktrees/login" }] } as unknown as Workspace;
    const panes = guestPanes(rest([
      { pane: "w1:p1", folder: "/work/modakbul/docs", name: "강의 정산" },
      { pane: "w1:p2", folder: "/work/modakbul/.worktrees/login", name: "로그인 시험" },
      { pane: "w1:p3", folder: "/work/modakbul", name: "리마인드 확인" },
      { pane: "w1:p4", folder: "/scratch", name: "정리" },
    ]), [modakbul], TERMINAL);
    const names = (list: readonly { label: string }[] | undefined) => (list ?? []).map((pane) => pane.label);
    const none = new Set<string>();
    // Both checkouts drawn as rows: each pane under the deepest checkout that holds its folder, in the order they came.
    const id = (label: string) => panes.find((pane) => pane.label === label)!.id;
    const bothRows = { open: true, rows: new Set(["main", "login"]), folded: none };
    const open = guestPlaces(panes, "modakbul", bothRows);
    expect(names(open.byCheckout.get("main"))).toEqual(["강의 정산", "리마인드 확인"]);
    expect(names(open.byCheckout.get("login"))).toEqual(["로그인 시험"]);
    expect(open.atEnd).toEqual([]);
    expect(guestFoldInFront(panes, id("로그인 시험"), "modakbul", bothRows)).toBeNull();
    // The worktree waits in the closed 다른 체크아웃 fold: its pane is hidden with it, not moved out, and that fold holds it in front.
    const otherFolded = { open: true, rows: new Set(["main"]), folded: new Set(["login"]) };
    const placed = guestPlaces(panes, "modakbul", otherFolded);
    expect([names(placed.byCheckout.get("main")), names(placed.byCheckout.get("login")), names(placed.atEnd)]).toEqual([["강의 정산", "리마인드 확인"], [], []]);
    expect(guestFoldInFront(panes, id("로그인 시험"), "modakbul", otherFolded)).toBe("others");
    expect(guestFoldInFront(panes, id("강의 정산"), "modakbul", otherFolded)).toBeNull();
    // The project's row stands for its main checkout, which draws no row: its panes stand at the project's end.
    const mainUnrowed = guestPlaces(panes, "modakbul", { open: true, rows: new Set(["login"]), folded: none });
    expect([names(mainUnrowed.atEnd), names(mainUnrowed.byCheckout.get("login"))]).toEqual([["강의 정산", "리마인드 확인"], ["로그인 시험"]]);
    // Every checkout under 정리할 것: the tree draws none, and all its panes stand at its end.
    expect(names(guestPlaces(panes, "modakbul", NO_CHECKOUT_ROWS).atEnd)).toEqual(["강의 정산", "로그인 시험", "리마인드 확인"]);
    // The project folded: none of its panes stands, and the project's own fold holds the one in front.
    const projectFolded = { open: false, rows: none, folded: none };
    const folded = guestPlaces(panes, "modakbul", projectFolded);
    expect([folded.byCheckout.size, folded.atEnd.length]).toEqual([0, 0]);
    expect(guestFoldInFront(panes, id("로그인 시험"), "modakbul", projectFolded)).toBe("project");
    // A pane in no folder of the project is not the project's: no fold of it holds it, and it stands outside.
    expect([...open.byCheckout.values()].flat().concat(open.atEnd).some((pane) => pane.label === "정리")).toBe(false);
    expect(guestFoldInFront(panes, id("정리"), "modakbul", projectFolded)).toBeNull();
    expect(names(guestsOutside(panes, new Set(["modakbul"])))).toEqual(["정리"]);
    // A project the list draws no tree for (another device's) leaves its panes outside too.
    expect(names(guestsOutside(panes, new Set()))).toEqual(["강의 정산", "로그인 시험", "리마인드 확인", "정리"]);
  });

  it("opens a machine's head unless folded in that place, and marks a folded head that holds the pane in front (operator review 2026-11-25)", () => {
    const panes = guestPanes(rest([{ pane: "w1:p1", folder: "/work/hide", name: "결제" }, { pane: "w1:p2", folder: "/scratch", name: "로그" }]), [project("hide", "/work/hide")], TERMINAL);
    const [machine] = byMachine(panes.filter((pane) => pane.projectId === "hide"));
    const folds = [{ device_id: "macbook", folder: "" }];
    // Folded outside every project only: the head in the project stays open.
    expect(guestHead(folds, machine!, "/work/hide", null)).toEqual({ open: true, current: false });
    expect(guestHead(folds, machine!, "", null)).toEqual({ open: false, current: false });
    const here = [{ device_id: "macbook", folder: "/work/hide" }, { device_id: "windows", folder: "/work/hide" }];
    expect(guestHead(here, machine!, "/work/hide", null)).toEqual({ open: false, current: false });
    expect(guestHead(here, machine!, "/work/hide", panes[0]!.id)).toEqual({ open: false, current: true });
    // Open, it holds nothing: the row itself is marked.
    expect(guestHead([], machine!, "/work/hide", panes[0]!.id)).toEqual({ open: true, current: false });
    // A pane of another place is not this head's.
    expect(guestHead(here, machine!, "/work/hide", panes[1]!.id)).toEqual({ open: false, current: false });
  });

  it("does only the closed set to another machine's pane (D-74)", () => {
    for (const command of ["split_right", "split_down", "new_tab", "rename_tab", "start_agent"]) expect(guestPaneRefuses(command)).toBe(true);
    for (const command of ["close_pane", "close_tab", "search", "text_larger"]) expect(guestPaneRefuses(command)).toBe(false);
    expect(isGuestPaneId("guest:macbook:pane:w1:p1")).toBe(true);
    expect(isGuestPaneId("remote:macbook:pane:w1:p1")).toBe(false);
    expect(isGuestPaneId("w1:p1")).toBe(false);
  });
});

describe("a connected machine's own Needs You and Done (PRD device-connect-iroh D-50, B49)", () => {
  const told = (rows: { id: string; group: "needs_you" | "done" }[]): SnapshotRest =>
    ({
      navigator: {
        peers: [{ key: KEY, device_id: "windows", name: "Windows PC", connected: true }],
        peer_work: [{ device_id: "windows", key: KEY, needs_you: 1, done: 1, rows: rows.map((row) => ({ ...row, title: row.id, agent_kind: "claude", mark: "turn", status_code: "question" })) }],
      },
    }) as SnapshotRest;

  it("lists each row under its own state with its machine's name", () => {
    const state = told([{ id: "w1:p1", group: "needs_you" }, { id: "w1:p2", group: "done" }]);
    expect(peerRows(state, "needs_you").map(({ row, machine, deviceId }) => [row.id, machine, deviceId])).toEqual([["w1:p1", "Windows PC", "windows"]]);
    expect(peerRows(state, "done").map(({ row }) => row.id)).toEqual(["w1:p2"]);
  });

  it("lists nothing of a machine that told nothing", () => {
    expect(peerRows({ navigator: {} } as SnapshotRest, "needs_you")).toEqual([]);
    expect(peerRows(null, "done")).toEqual([]);
  });

  // mission-135 peer: which lines stand is the core's notice list; their words are the machine's told lines.
  it("lists a machine's agent rows and those of its own lines the core's list stands", () => {
    const state = told([{ id: "w1:p1", group: "needs_you" }]);
    const work = state.navigator!.peer_work![0]!;
    work.lines_needs_you = 2;
    work.lines = [
      { kind: "mission", id: "mission-1", title: "Ship it" },
      { kind: "bot", id: "ask-3", title: "Merge the fix?" },
    ];
    const line = (kind: string, id: string) => ({ kind: "peer_own_line" as const, place: { kind: "peer_line" as const, device: "windows", line: kind, id }, group: "needs_you" as const, alerts: { dot: false, count: true, push: true } });
    // The list stands the mission alone: a told line the core does not list is not drawn.
    state.navigator!.notices = { items: [line("mission", "mission-1")], tiles: [] };
    const shown = (group: "needs_you" | "done") => peerMachines(state, group).flatMap((machine) => peerOrder(machine, group, "sidebar"));
    const entries = shown("needs_you");
    expect(entries.map((entry) => ("row" in entry ? entry.row.id : `${entry.line.kind}:${entry.line.title}`))).toEqual(["mission:Ship it", "w1:p1"]);
    expect(peerRows(state, "needs_you").map(({ row }) => row.id)).toEqual(["w1:p1"]);
    expect(shown("done")).toEqual([]);
    // Its lines to read come from their own told list, whatever id one shares with a line that asks (mission-181).
    work.lines_done = 1;
    work.done_lines = [{ kind: "bot", id: "ask-3", title: "#3 Merged" }];
    state.navigator!.notices.items.push({ ...line("bot", "ask-3"), kind: "peer_done_line", group: "done" });
    expect(shown("done").map((entry) => ("line" in entry ? [entry.group, entry.line.title] : null))).toEqual([["done", "#3 Merged"]]);
    expect(shown("needs_you")).toHaveLength(2);
    // A machine of a build before the lines: its agent rows alone.
    delete work.lines;
    delete work.lines_needs_you;
    expect(shown("needs_you").map((entry) => ("row" in entry ? entry.row.id : entry.line.id))).toEqual(["w1:p1"]);
  });

  // Told by another computer in the order its own lists stand its rows: the newest row on top, its lines apart (`told.rs`).
  const machine = () => {
    const state = told([
      { id: "done", group: "done" },
      { id: "talked", group: "needs_you" },
      { id: "asked", group: "needs_you" },
    ]);
    const work = state.navigator!.peer_work![0]!;
    // `talked` worked last, and `asked` asked last: the 프로젝트 list stands them by the first, the 태스크 list by the second.
    Object.assign(work.rows![0]!, { changed_at_unix_ms: 40, request_since_unix_ms: 40, standing: "02|a" });
    Object.assign(work.rows![1]!, { changed_at_unix_ms: 90, request_since_unix_ms: 10, standing: "00|b" });
    Object.assign(work.rows![2]!, { changed_at_unix_ms: 80, request_since_unix_ms: 30, standing: "00|a" });
    work.needs_you = 2;
    work.lines = [{ kind: "bot", id: "newest", title: "", changed_at_unix_ms: 50 }, { kind: "bot", id: "middle", title: "", changed_at_unix_ms: 20 }];
    work.lines_needs_you = 2;
    work.done_lines = [{ kind: "bot", id: "old", title: "", changed_at_unix_ms: 5 }, { kind: "bot", id: "new", title: "", changed_at_unix_ms: 60 }];
    work.lines_done = 11;
    const item = (group: "needs_you" | "done") => ({ id }: { id: string }) => ({ kind: "peer_own_line" as const, place: { kind: "peer_line" as const, device: "windows", line: "bot", id }, group, alerts: { dot: false, count: true, push: false } });
    state.navigator!.notices = { items: [...work.lines.map(item("needs_you")), ...work.done_lines.map(item("done"))], tiles: [] };
    return state;
  };
  const stood = (state: SnapshotRest, group: "needs_you" | "done", list: "tasks" | "sidebar") =>
    peerMachines(state, group).flatMap((one) => peerOrder(one, group, list)).map((entry) => ("row" in entry ? entry.row.id : entry.line.id));

  it("stands a machine's rows and lines together as each of its own two lists does", () => {
    const state = machine();
    expect(stood(state, "needs_you", "sidebar")).toEqual(["newest", "middle", "talked", "asked"]);
    expect(stood(state, "needs_you", "tasks")).toEqual(["newest", "asked", "middle", "talked"]);
    // In 읽을 것 the 프로젝트 list stands the lines by time among the rows, and the 태스크 list before them.
    expect(stood(state, "done", "sidebar")).toEqual(["new", "done", "old"]);
    expect(stood(state, "done", "tasks")).toEqual(["new", "old", "done"]);
  });

  it("keeps the told order of a machine whose build tells no place in its lists, its lines still by time", () => {
    const state = machine();
    for (const row of state.navigator!.peer_work![0]!.rows!) {
      delete row.standing;
      delete row.request_since_unix_ms;
    }
    expect(stood(state, "needs_you", "tasks")).toEqual(["talked", "asked", "newest", "middle"]);
  });

  it("counts what the machine counts, past what it told", () => {
    const state = machine();
    expect(peerCount(peerMachines(state, "needs_you"))).toBe(4);
    expect(peerCount(peerMachines(state, "done"))).toBe(12);
    expect(peerMachines(null, "done")).toEqual([]);
  });
});
