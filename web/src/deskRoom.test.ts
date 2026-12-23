import { describe, expect, it } from "vitest";
import { deskThread } from "./deskFront";
import { agentShowDesk, clearFromList, closeAutomation, closeLastTab, closePage, closeSettings, closeThread, DESK_ROOM_CLOSED, deskFindPlace, filesShown, keptRoom, leaveThreadsList, openOutside, panelFolded, selectTab, showPanel, tabFor, toTab, type DeskRoomWindow, deskShown, editAutomationOver, endTerminal, followMoved, forgetFromList, hideDesk, leaveRoom, leftSession, namesView, openAutomationSide, openBot, activeBox, openPage, openSession, openSettings, openStart, openThread, outputNamed, rightSide, roomWidths, sentStart, showDesk, showStart, showViews, takeAnswer, takeKeyboard, takeSeek, threadFilesPress, threadPick, toggleExpanded, closeTree, toggleExplorer, toggleLeft, toggleProjectFiles, toggleTerminal, toTop, enterBox, filesProject, pressPlace, pressTab, showPicture, takeRight, toggleFilesProject } from "./deskRoom";
import type { DeskMoved, DeskOutput } from "./snapshot";
import { hidePart } from "./threadView";

/** A page line as the thread's reader makes it of a `hide browser open <target>` call whose answer named `viewId` (`hidePart`). */
function typedPage(target: string, viewId: string | null = null): DeskOutput {
  const drawn = hidePart({ kind: "view", view: "browser", target, view_id: viewId }, { session: (name) => ({ name, mark: null, agent_kind: null, pane_id: null }), plan: null, missions: undefined });
  if (drawn?.kind !== "view" || !drawn.output) throw new Error(`no page line for ${target}`);
  return drawn.output;
}

// Expected answers are PRD desk-2-ui D-05, D-15, B16-B26 and PRD
// desk-own-desk D-02, D-03, D-05, D-14, D-16, B6, B9, B13, B16, B18,
// B36, B37, B40, the operator's decision of 2026-12-09 (thread #66), and
// docs/ui-behavior/desk.md. Desk's desk's tabs are the core's; the window
// keeps what its left shows.

const output = (id: string, kind: DeskOutput["kind"] = "image"): DeskOutput => ({ id, kind, label: `${id}.png`, thumb: null, seen: false, pr_state: null, device_id: "local", checkout: "/repo", path: `/repo/${id}.png`, url: null });

describe("Desk's room", () => {
  // PRD bot-thread-analysis B10: a record line's source chip asks for an item of its thread, on the thread already open
  // too; its replies spend the press, and any other open or leaving the room lets it go.
  it("carries a source chip's item to the thread until its replies go there", () => {
    const sought = openThread(DESK_ROOM_CLOSED, 75, "jekyll", { item: 12 });
    expect(sought).toMatchObject({ bot: "jekyll", thread: 75, seek: { thread: 75, item: 12 } });
    const again = openThread(sought, 75, "jekyll", { item: 3 });
    expect(again.seek).toEqual({ thread: 75, item: 3 });
    expect(takeSeek(again, again.seek!).seek).toBeNull();
    expect(takeSeek(again, { thread: 75, item: 12 }), "a press already replaced is not spent").toBe(again);
    expect(openThread(sought, 80, "jekyll").seek).toBeNull();
    expect(leaveRoom(sought).seek).toBeNull();
    expect(openThread(DESK_ROOM_CLOSED, 75).seek).toBeNull();
  });

  // Operator decision 2026-12-09, thread #66: a session opens at the left, and the thread stays at the right.
  it("opens a session at the left and keeps the thread at the right", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12);
    const open = openSession(thread, "p4");
    expect(open).toMatchObject({ thread: 12, left: { session: { pane: "p4", terminal: true }, tree: null, expanded: false, views: false, opened: ["p4"], cleared: [], opener: "content" } });
    expect(rightSide(open, false)).toBe("thread");
    expect(leftSession(open)).toBe("p4");
    // From 개요 it is the conversation's own: it opens in 파일 (mission-168).
    expect(rightSide(openSession(DESK_ROOM_CLOSED, "p4"), false)).toBe("files");
    // Closing the left leaves the thread; closing the thread leaves the 스레드 list and folds the thread's left.
    expect(hideDesk(open)).toMatchObject({ thread: 12, left: null });
    expect(closeThread(open)).toMatchObject({ thread: null, left: null, tab: "threads" });
  });

  it("holds one thing at the left: a session gives way to the desk's tabs and the desk's tabs to a session", () => {
    const open = openSession(openThread(DESK_ROOM_CLOSED, 12), "p4");
    const desk = showDesk(open);
    expect(desk.left).toEqual({ session: null, tree: null, expanded: false, views: false, opened: ["p4"], cleared: [], opener: "content" });
    expect(deskShown(desk, 2)).toBe(true);
    expect(openSession(desk, "p5").left?.session).toEqual({ pane: "p5", terminal: true });
    expect(showDesk(desk)).toBe(desk);
    // The desk's own agent opening a file does not take away a session the operator reads (B35).
    expect(agentShowDesk(open)).toBe(open);
    expect(agentShowDesk(hideDesk(open)).left).toEqual({ session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" });
  });

  // Mission-109's walk on main: a 답하기 on a card whose session was not open gave no keyboard (regression of pull request 3076).
  it("names the session a 답하기 was pressed for until that session's box takes it, and lets it go on any other open", () => {
    const pressed = openSession(DESK_ROOM_CLOSED, "p1", { answer: true });
    expect(pressed).toMatchObject({ left: { session: { pane: "p1" } }, answer: "p1" });
    expect(takeAnswer(pressed, "p2")).toBe(pressed);
    expect(takeAnswer(pressed, "p1").answer).toBeNull();
    // Pressed again while open, it asks again.
    expect(openSession(takeAnswer(pressed, "p1"), "p1", { answer: true }).answer).toBe("p1");
    // Another session opened, the same one opened for another reason, the left folded or the room left: nothing is left to take.
    expect(openSession(pressed, "p2").answer).toBeNull();
    expect(openSession(pressed, "p1").answer).toBeNull();
    expect(hideDesk(pressed).answer).toBeNull();
    expect(showDesk(pressed).answer).toBeNull();
    expect(leaveRoom(pressed).answer).toBeNull();
    // Its pane gone and the session resumed in another: the press ends, and the resumed pane takes nothing (review F1).
    expect(followMoved(pressed, [{ pane_id: "p1", live_pane_id: "p9" } satisfies DeskMoved])).toMatchObject({ left: { session: { pane: "p9" } }, answer: null });
    // Another pane moving leaves the press where it is.
    expect(followMoved(pressed, [{ pane_id: "p2", live_pane_id: "p9" } satisfies DeskMoved]).answer).toBe("p1");
  });

  // Operator decision 2026-11-27: every left floats over the room, so leaving the room folds them all.
  it("folds the left, a session there with it, when the room is left, keeping the thread at the right", () => {
    const room = toggleExplorer(toggleExpanded(openSession(openThread(DESK_ROOM_CLOSED, 12), "p1", { answer: true })));
    expect(leaveRoom(room)).toEqual(openThread(DESK_ROOM_CLOSED, 12));
    const bare = openThread(DESK_ROOM_CLOSED, 12);
    expect(leaveRoom(bare)).toEqual(bare);
  });

  // Operator decision 2026-12-01: `터미널 ⌘J` turns the left between the session's terminal and its conversation, whose
  // box then takes the keyboard. Operator, thread #94, 2026-12-11: every way in opens a session on its terminal, an
  // asking one too, the session shown stays as ⌘J turned it, and a way in that picks (a mission node's 대화) gets it.
  it("opens a session on its terminal, keeps the one shown as ⌘J turned it, and gives a way in that picks its pick", () => {
    const open = openSession(DESK_ROOM_CLOSED, "p1");
    expect(open.left?.session).toEqual({ pane: "p1", terminal: true });
    expect(toggleTerminal(DESK_ROOM_CLOSED)).toBe(DESK_ROOM_CLOSED);
    const talk = toggleTerminal(open);
    expect(talk).toMatchObject({ left: { session: { pane: "p1", terminal: false } }, answer: "p1" });
    expect(toggleTerminal(takeAnswer(talk, "p1"))).toEqual(open);
    // Opened again, the session on its conversation stays there, a question pressed asking for its box.
    const reading = takeAnswer(talk, "p1");
    expect(openSession(reading, "p1")).toBe(reading);
    expect(openSession(reading, "p1", { answer: true })).toEqual({ ...reading, answer: "p1" });
    // On its terminal a question pressed keeps it there, asking for the keyboard there.
    expect(openSession(open, "p1", { answer: true })).toEqual({ ...open, answer: "p1" });
    // Another session opens on its terminal, asking or not.
    expect(openSession(reading, "p2").left?.session).toEqual({ pane: "p2", terminal: true });
    expect(openSession(reading, "p2", { answer: true })).toMatchObject({ left: { session: { pane: "p2", terminal: true } }, answer: "p2" });
    expect(endTerminal(open).left?.session).toEqual({ pane: "p1", terminal: false });
    expect(followMoved(open, [{ pane_id: "p1", live_pane_id: "p9" }] as DeskMoved[]).left?.session).toEqual({ pane: "p9", terminal: false });
    // A mission node's 대화 opens the worker on its conversation, its 터미널 on its terminal, shown or not.
    expect(openSession(DESK_ROOM_CLOSED, "p1", { terminal: false }).left?.session).toEqual({ pane: "p1", terminal: false });
    expect(openSession(open, "p1", { terminal: false }).left?.session).toEqual({ pane: "p1", terminal: false });
    expect(openSession(reading, "p1", { terminal: true }).left?.session).toEqual({ pane: "p1", terminal: true });
  });

  it("draws the left only while it is not folded and holds a session, a tree or a tab, so its last tab closing closes it (B6)", () => {
    const shown = showDesk(DESK_ROOM_CLOSED);
    expect([deskShown(shown, 2), deskShown(shown, 0), deskShown(DESK_ROOM_CLOSED, 2)]).toEqual([true, false, false]);
    expect(deskShown(openSession(DESK_ROOM_CLOSED, "p1"), 0)).toBe(true);
    expect(deskShown(toggleProjectFiles(DESK_ROOM_CLOSED, "ws-app", 0), 0)).toBe(true);
    expect(closeLastTab(shown).left, "the last tab closing folds it").toBeNull();
    const thread = openThread(DESK_ROOM_CLOSED, 4);
    for (const holds of [openSession(thread, "p1"), toggleProjectFiles(thread, "ws-app", 0)]) expect(closeLastTab(holds)).toBe(holds);
  });

  it("opens and closes the session's tree with 파일 ⇧⌘E, and only with a session at the left (B37)", () => {
    expect(toggleExplorer(DESK_ROOM_CLOSED)).toBe(DESK_ROOM_CLOSED);
    const open = toggleExplorer(openSession(DESK_ROOM_CLOSED, "p1"));
    expect(open.left).toEqual({ session: { pane: "p1", terminal: true }, tree: { pane: "p1" }, expanded: false, views: false, opened: ["p1"], cleared: [], opener: "content" });
    expect(toggleExplorer(open).left?.tree).toBeNull();
    // Another session's checkout is not this one's: its tree closes; a project's tree stays.
    expect(openSession(open, "p2").left?.tree).toBeNull();
    expect(openSession(toggleProjectFiles(open, "ws-app", 0), "p2").left?.tree).toEqual({ project: "ws-app" });
    // The tree follows its pane to where the session runs now.
    expect(followMoved(open, [{ pane_id: "p1", live_pane_id: "p9" }] as DeskMoved[]).left?.tree).toEqual({ pane: "p9" });
  });

  it("closes the tree from its head's fold as its list icon does, the session beside it staying and a left holding nothing else folding (operator, 2026-12-19)", () => {
    const beside = toggleExplorer(openSession(DESK_ROOM_CLOSED, "p1"));
    expect(closeTree(beside, 0).left?.tree).toBeNull();
    expect(closeTree(beside, 0).left?.session).toEqual({ pane: "p1", terminal: true });
    const alone = toggleProjectFiles(openThread(DESK_ROOM_CLOSED, 4), "ws-app", 0);
    expect(closeTree(alone, 0)).toEqual(toggleProjectFiles(alone, "ws-app", 0));
    expect(closeTree(DESK_ROOM_CLOSED, 0), "no tree, nothing moves").toBe(DESK_ROOM_CLOSED);
  });

  it("covers Desk's chat with ⤢ and goes back with it again (B40)", () => {
    const room = showDesk(DESK_ROOM_CLOSED);
    expect(toggleExpanded(room).left?.expanded).toBe(true);
    expect(toggleExpanded(toggleExpanded(room))).toEqual(room);
    expect(toggleExpanded(DESK_ROOM_CLOSED)).toBe(DESK_ROOM_CLOSED);
  });


  it("gives up the view width first, covers Desk's place when both floors do not fit, and floats the session over a too-narrow chat (B24)", () => {
    const stored = { view_width: 700, session_width: 520 };
    expect(roomWidths(1600, 0, stored, true)).toEqual({ session: 520, view: 700, viewMax: 1080, panelCovers: false, sessionFloats: false, stripped: false });
    expect(roomWidths(1000, 0, stored, true)).toEqual({ session: 520, view: 480, viewMax: 480, panelCovers: false, sessionFloats: false, stripped: false });
    expect(roomWidths(800, 0, stored, true)).toMatchObject({ session: 520, view: 280, panelCovers: true, sessionFloats: true });
    // A 720 window with a 340 sidebar, a thread open in the room (verify round 1 V1): with the desk shown, the thread
    // gives way to its floor and the desk's floor fits beside it over the sidebar; with none shown, the thread keeps the room.
    const fresh = { view_width: null, session_width: null };
    expect(roomWidths(380, 340, fresh, true, true)).toMatchObject({ session: 360, view: 360, panelCovers: false });
    expect(roomWidths(380, 340, fresh, true), "half the room, held at its floor").toMatchObject({ session: 360 });
    expect(roomWidths(380, 0, fresh, true, true)).toMatchObject({ session: 360, panelCovers: true });
    // A wide window, first or dragged widths, draws the same with the desk shown.
    expect(roomWidths(1600, 0, stored, true, true)).toEqual(roomWidths(1600, 0, stored, true));
    expect(roomWidths(1100, 340, fresh, true, true)).toEqual(roomWidths(1100, 340, fresh, true));
  });

  it("opens Desk's desk first over the sidebar up to the window's margin, and keeps a dragged width (Doop ③-다)", () => {
    const fresh = { view_width: null, session_width: null };
    // A 1440 window with a 340 sidebar: the right panel takes half the room, and the desk's left edge lands at 140.
    expect(roomWidths(1100, 340, fresh, true)).toMatchObject({ session: 550, view: 750, viewMax: 890 });
    expect(roomWidths(1100, 340, fresh, false)).toMatchObject({ session: 0, view: 1300 });
    expect(roomWidths(1100, 340, { view_width: 520, session_width: null }, true)).toMatchObject({ view: 520 });
    expect(roomWidths(1100, 340, { view_width: 2000, session_width: null }, true)).toMatchObject({ view: 890 });
  });

  it("finds the View a thread's file names by its absolute path, `.` and `..` read, or with a Windows device's backslashes", () => {
    const posix = { ...output("notes"), path: "/repo/docs/notes.md" };
    expect([namesView(posix, "/repo/docs/notes.md"), namesView(posix, "/repo/./docs/x/../notes.md")]).toEqual([true, true]);
    expect([namesView(posix, "/other/docs/notes.md"), namesView(posix, "docs\\notes.md")]).toEqual([false, false]);
    const windows = { ...output("notes"), path: "C:/repo/docs/notes.md" };
    expect([namesView(windows, "C:\\repo\\docs\\notes.md"), namesView(windows, "c:/repo/docs/notes.md")]).toEqual([true, true]);
  });

  it("never names a View by a relative spelling, which a file of the same name in another folder would also end with", () => {
    const posix = { ...output("notes"), path: "/repo/docs/notes.md" };
    expect([namesView(posix, "docs/notes.md"), namesView(posix, "./notes.md"), namesView(posix, "notes.md")]).toEqual([false, false, false]);
  });
});

describe("the output a session's own line names (B27)", () => {
  const listed = { ...output("view-1"), device_id: "deepbox", checkout: "/home/me/repo", path: "/home/me/repo/shot.png" };
  const typed = (path: string): DeskOutput => ({ ...output(path), id: path, device_id: null, checkout: null, path });

  it("is the card's output, with its device and checkout, when the card lists the file", () => {
    expect(outputNamed([listed], typed("/home/me/repo/shot.png"), { device: "deepbox", checkout: "/home/me/repo", folder: "/home/me/repo" }, "mac")).toBe(listed);
  });

  it("takes the session's device and checkout for a file the card does not list, so it is read there and not on this machine", () => {
    const read = outputNamed([], typed("/home/me/repo/new.md"), { device: "deepbox", checkout: "/home/me/repo", folder: "/home/me/repo" }, "mac");
    expect(read).toMatchObject({ device_id: "deepbox", checkout: "/home/me/repo", path: "/home/me/repo/new.md" });
  });

  it("reads a relative spelling under the session's own folder, on this machine and on a device, a Windows one's backslashes as /", () => {
    expect(outputNamed([], typed("docs/report.pdf"), { device: "mac", checkout: "/work/repo", folder: "/work/repo/web" }, "mac")).toMatchObject({ device_id: null, path: "/work/repo/web/docs/report.pdf" });
    expect(outputNamed([], typed("../shot.png"), { device: "deepbox", checkout: "/home/me/repo", folder: "/home/me/repo/app" }, "mac")).toMatchObject({ device_id: "deepbox", checkout: "/home/me/repo", path: "/home/me/repo/shot.png" });
    expect(outputNamed([], typed(".\\out\\run.log"), { device: "winbox", checkout: "C:/src/repo", folder: "C:/src/repo" }, "mac")).toMatchObject({ path: "C:/src/repo/out/run.log" });
  });

  it("is the View its call's answer named, never another View of the same name in another folder, for a page and a file alike", () => {
    // As the core lists a session's Views (`desk/jobs.rs`): two folders each hold an index.html and a notes.md.
    const page = (id: string, url: string): DeskOutput => ({ ...output(id, "page"), label: id, path: null, device_id: "mac", checkout: "/work/repo", url });
    const file = (id: string, path: string): DeskOutput => ({ ...output(id, "doc"), path, device_id: "mac", checkout: "/work/repo" });
    const pageA = page("v1", "file:///work/repo/a/index.html");
    const pageB = page("v2", "file:///work/repo/b/index.html");
    const notesA = file("v3", "/work/repo/a/notes.md");
    const notesB = file("v4", "/work/repo/b/notes.md");
    const listed = [pageA, pageB, notesA, notesB];
    const place = { device: "mac", checkout: "/work/repo", folder: "/work/repo/a" };
    // A listed page that shows a file is that file, read where its View's checkout is (mission-123 conv-marks).
    expect(outputNamed(listed, typedPage("index.html", "v2"), place, "mac", "v2")).toEqual({ ...pageB, path: "/work/repo/b/index.html", url: null });
    expect(outputNamed(listed, typedPage("github.com/with-hide/hide/pull/2529/files", "v1"), place, "mac", "v1")).toEqual({ ...pageA, path: "/work/repo/a/index.html", url: null });
    // A page at a web address stays its page.
    const web = page("v5", "https://github.com/with-hide/hide/pull/2529");
    expect(outputNamed([...listed, web], typedPage("https://github.com/with-hide/hide/pull/2529", "v5"), place, "mac", "v5")).toBe(web);
    expect(outputNamed(listed, typed("notes.md"), place, "mac", "v4")).toBe(notesB);
  });

  it("leaves a page line whose call named no View, or a View the card no longer lists, as what it typed: its file or its address", () => {
    const pageA = { ...output("v1", "page"), path: null, url: "file:///work/repo/a/index.html" };
    const place = { device: "mac", checkout: "/work/repo", folder: "/work/repo/a" };
    // A page file typed by a relative path is that file under the session's folder, as a file line is, never the View.
    const refused = typedPage("index.html");
    expect(outputNamed([pageA], refused, place, "mac", null)).toEqual({ ...refused, path: "/work/repo/a/index.html" });
    const closed = typedPage("github.com/with-hide/hide/pull/2529/files", "v9");
    expect(outputNamed([pageA], closed, place, "mac", "v9")).toBe(closed);
  });

  it("leaves a line whose call named no View as its words when they are relative, though the agent's folder holds a View of that name after a cd", () => {
    // The pane's folder is /work/repo; the agent ran `cd b` and then `hide file open notes.md` and `hide browser open index.html`, which were refused.
    const notesA = { ...output("v3", "doc"), path: "/work/repo/notes.md", device_id: "mac", checkout: "/work/repo" };
    const pageA = { ...output("v1", "page"), path: null, url: "file:///work/repo/index.html", device_id: "mac", checkout: "/work/repo" };
    const place = { device: "mac", checkout: "/work/repo", folder: "/work/repo" };
    expect(outputNamed([notesA, pageA], typed("notes.md"), place, "mac", null)).not.toBe(notesA);
    const page = typedPage("index.html");
    expect(outputNamed([notesA, pageA], page, place, "mac", null)).toEqual({ ...page, path: "/work/repo/index.html" });
    // Words that name one View alone still find it: an absolute path, an address with its scheme.
    expect(outputNamed([notesA, pageA], typed("/work/repo/notes.md"), place, "mac", null)).toBe(notesA);
    // A page typed by its file's absolute path, as the thread reads `file:///work/repo/index.html`, finds the View showing it.
    expect(outputNamed([notesA, pageA], typed("/work/repo/index.html"), place, "mac", null)).toMatchObject({ id: "v1", path: "/work/repo/index.html", url: null, device_id: "mac" });
  });

  it("leaves a file of this machine's own session as typed", () => {
    const own = typed("/work/repo/a.md");
    expect(outputNamed([], own, { device: "mac", checkout: "/work/repo", folder: "/work/repo" }, "mac")).toBe(own);
    expect(outputNamed([], own, null, "mac")).toBe(own);
  });
});

// PRD hide-bot-threads D-15, B11, B15; operator decision 2026-12-09, thread #66: a thread stands at the right with its
// replies, whatever stands at the left; closing it brings 한눈에 back.
describe("a thread at the right", () => {
  it("opens on its replies, and never gives way to a session", () => {
    const replies = openThread(DESK_ROOM_CLOSED, 12);
    expect(replies).toMatchObject({ thread: 12, left: null });
    expect(rightSide(replies, panelFolded(replies, true, false)), "it opens a folded panel").toBe("thread");
    const session = openSession(replies, "p4");
    expect(session.thread).toBe(12);
    expect(openThread(session, 12), "pressed again, only its box takes the cursor").toEqual({ ...session, keyboard: "side" });
    expect(deskThread(session, null)).toBe(12);
  });

  // Contract B21: a thread pressed anywhere, already open or not, gives its box the cursor, which takes it once; a close
  // from the operator gives it to the conversation's box, and any other open lets it go.
  it("asks for its box's keyboard when it opens until the box takes it or the room moves on", () => {
    const asked = openThread(DESK_ROOM_CLOSED, 12);
    expect(asked).toMatchObject({ thread: 12, box: "side", keyboard: "side" });
    const taken = takeKeyboard(asked, "side");
    expect(taken.keyboard).toBeNull();
    expect(takeKeyboard(asked, "centre"), "the other box takes nothing").toBe(asked);
    expect(openThread(taken, 12).keyboard, "already open").toBe("side");
    expect(openThread(taken, 12, taken.bot, { reply: false }).keyboard, "an open that only shows it").toBeNull();
    expect(openSession(asked, "p4").keyboard).toBeNull();
    expect(closeThread(asked)).toMatchObject({ thread: null, box: "centre", keyboard: null });
    expect(closeThread(asked, true)).toMatchObject({ thread: null, box: "centre", keyboard: "centre" });
  });

  // Contract B21, B22: each bot comes back to the box it was left in, and the dimmed one follows the cursor, never the scroll or a
  // selection, which change nothing here.
  it("keeps which of the two boxes is open by bot, and opens the centre's while nothing at the right has a box", () => {
    const none = { centre: false, side: false };
    const both = openThread(DESK_ROOM_CLOSED, 12, "a");
    expect(activeBox(both, false, none)).toBe("side");
    const centre = enterBox(both, "centre");
    expect(centre).toMatchObject({ box: "centre", keyboard: "centre" });
    expect(activeBox(centre, false, none)).toBe("centre");
    expect(activeBox(centre, true, none), "a narrow room's right side stands over the conversation").toBe("side");
    const other = openThread(openBot(centre, "b"), 3, "b");
    expect(other.box).toBe("side");
    expect(openBot(other, "a", { thread: 12 })).toMatchObject({ thread: 12, box: "centre" });
    expect(openBot(openBot(other, "a"), "b", { thread: 3 })).toMatchObject({ thread: 3, box: "side", keyboard: "side" });
    expect(activeBox({ ...both, settings: { id: "a" } }, false, none), "the settings have no box").toBe("centre");
    expect(activeBox(both, false, { centre: false, side: true }), "a blocked box never takes the cursor from the other").toBe("centre");
    expect(enterBox(DESK_ROOM_CLOSED, "side")).toBe(DESK_ROOM_CLOSED);
  });

  // Contract B6 (drawing 07): `스레드 열기` stands an empty new thread; its first send puts the thread in its place.
  it("stands a new thread from a message until its first words are taken, and only there", () => {
    const start = { conversation: 99, item: 10 };
    const open = openStart(openThread(DESK_ROOM_CLOSED, 12), start);
    expect(open).toMatchObject({ thread: null, start, box: "side", keyboard: "side" });
    expect(rightSide(open, panelFolded(open, true, false))).toBe("start");
    expect(sentStart(open, start, 13)).toMatchObject({ thread: 13, start: null, keyboard: "side" });
    const moved = openThread(open, 12);
    expect(moved.start).toBeNull();
    expect(sentStart(moved, start, 13), "the operator opened another thread meanwhile").toBe(moved);
    expect(sentStart(enterBox(open, "centre"), start, 13), "writing in the conversation, the cursor stays there").toMatchObject({ thread: 13, box: "centre", keyboard: null });
  });

  // Contract B23 (drawing 08): the message a thread started from is gone to with the side and the cursor staying; in a
  // narrow room the panel stands over the conversation, so it goes away, its thread kept for when it stands again.
  it("goes to the message a thread started from, the thread staying, the panel put away in a narrow room", () => {
    const start = { conversation: 99, item: 10 };
    const open = takeKeyboard(openThread(DESK_ROOM_CLOSED, 12), "side");
    expect(showStart(open, start, false), "the keyboard goes back to the box it was in").toEqual({ ...open, seek: { thread: 99, item: 10, exact: true }, keyboard: "side" });
    const narrow = showStart(open, start, true);
    expect(narrow).toMatchObject({ thread: 12, shown: false, keyboard: "centre", seek: { thread: 99, item: 10, exact: true } });
    expect(rightSide(narrow, panelFolded(narrow, false, true))).toBeNull();
  });

  // Operator decisions 2026-12-04 and 2026-12-09: each thread has its own left, and moving back to one shows it as it was
  // left: folded or not, covering the chat or not, its tree, and the session there on its conversation or its terminal.
  it("shows each thread's left as it was left", () => {
    const shown = showDesk(openThread(DESK_ROOM_CLOSED, 12));
    const other = openThread(shown, 3);
    expect(other.left, "another thread's left never opened comes folded").toBeNull();
    expect(openThread(other, 12).left, "back to the first thread: its desk shows again").toEqual({ session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" });
    const reading = toggleTerminal(openSession(other, "p4"));
    const back = openThread(openThread(reading, 12), 3);
    expect(back.left?.session, "a session there stands again, on its conversation as ⌘J left it").toEqual({ pane: "p4", terminal: false });
    expect(openThread(openThread(toggleTerminal(reading), 12), 3).left?.session, "and on its terminal").toEqual({ pane: "p4", terminal: true });
    expect(back.thread).toBe(3);
    const wide = toggleExpanded(toggleProjectFiles(other, "ws-app", 0));
    expect(openThread(openThread(wide, 12), 3).left, "its ⤢ and its tree come back").toEqual({ session: null, tree: { project: "ws-app" }, expanded: true, views: false, opened: [], cleared: [], opener: "content" });
    expect(openThread(hideDesk(openThread(wide, 12)), 3).left, "a left folded there stays here").not.toBeNull();
    expect(openThread(openThread(hideDesk(other), 12), 3).left, "a left folded when left comes back folded").toBeNull();
    // The 스레드 list has no left of its own; another bot's room starts with none.
    expect(closeThread(shown).left, "the list's left never opened").toBeNull();
    expect(openThread(closeThread(shown), 12).left, "the thread's left after its list").not.toBeNull();
    expect(openBot(shown, "creator").left, "another bot's room").toBeNull();
    expect(openThread(shown, 3, "creator").left, "another bot's thread").toBeNull();
    expect(deskThread(closeThread(shown), null)).toBeNull();
    // Leaving the room folds every left, so the room opens folded (operator decision 2026-11-27).
    const away = leaveRoom(openThread(shown, 3));
    expect(away.kept).toEqual([]);
    expect(openThread(away, 12).left).toBeNull();
  });

  it("keeps at most 32 lefts, the one left longest ago coming back folded", () => {
    let room = DESK_ROOM_CLOSED;
    for (let thread = 1; thread <= 34; thread++) room = showDesk(openThread(room, thread));
    room = openThread(room, 100);
    expect(room.kept).toHaveLength(32);
    expect(openThread(room, 1).left, "the oldest left").toBeNull();
    expect(openThread(room, 2).left, "the second oldest left").toBeNull();
    expect(openThread(room, 3).left, "the oldest one kept").not.toBeNull();
  });

  // Drawing ⑪ (operator decision 2026-12-04; B3): the bot settings stand over the panel in the room of the bot they edit,
  // what its tab drew set aside; their `‹` brings that tab back, and every other open in the panel and leaving the room close them.
  it("stands the bot settings over the panel in their bot's room, and their ‹ brings the tab under them back", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12, "b1");
    const here = openSettings(thread, { id: "b1" });
    expect(here).toMatchObject({ bot: "b1", thread: null, tab: "threads", shelf: { thread: 12, start: null }, settings: { id: "b1" }, shown: true });
    expect(rightSide(here, panelFolded(here, true, false)), "a folded panel opens for them").toBe("settings");
    expect(closeSettings(here), "the thread stands again under them").toMatchObject({ thread: 12, settings: null, shelf: null });
    const edit = openSettings(thread, { id: "b2" });
    expect(edit).toMatchObject({ bot: "b2", thread: null, tab: "overview", shelf: null, settings: { id: "b2" } });
    expect(rightSide(closeSettings(edit), false)).toBe("glance");
    for (const moved of [openThread(edit, 3), openBot(edit, "b1"), leaveRoom(edit), selectTab(edit, "files")]) expect(moved.settings).toBeNull();
    // A session opened from the conversation takes their place, in 파일 (operator decision 2026-12-18).
    expect(openSession(edit, "p4")).toMatchObject({ settings: null, tab: "files" });
  });

  // mission-135 bot-side-automation (operator 2026-12-07); B73: an automation pressed inside the room stands its detail in
  // the 자동화 tab; its `‹`, its bot's room left and leaving the room close it, and the tab keeps it while another is in front.
  it("stands an automation's detail in the 자동화 tab, kept there while another tab is in front", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12, "b1");
    const detail = openAutomationSide(thread, "a7");
    expect(detail).toMatchObject({ bot: "b1", tab: "automations", thread: null, shelf: { thread: 12 }, settings: null, automation: "a7" });
    expect(rightSide(detail, false)).toBe("automations");
    expect(openAutomationSide(detail, "a7")).toBe(detail);
    expect(closeAutomation(detail)).toMatchObject({ tab: "automations", automation: null });
    expect(openThread(detail, 3)).toMatchObject({ tab: "threads", thread: 3, automation: "a7" });
    expect(selectTab(selectTab(detail, "overview"), "automations").automation).toBe("a7");
    for (const moved of [openBot(detail, "b2"), leaveRoom(detail), closeAutomation(detail)]) expect(moved.automation).toBeNull();
    // Its 편집 stands over the bot until it is put away or the room is left.
    const editing = editAutomationOver(detail, "a7");
    expect(editing).toMatchObject({ automation: "a7", editing: { id: "a7", task: false } });
    // A card's 고치기 opens it with 지침 focused.
    expect(editAutomationOver(detail, "a7", true).editing).toEqual({ id: "a7", task: true });
    expect(editAutomationOver(editing, "a7")).toBe(editing);
    expect(editAutomationOver(editing, null).editing).toBeNull();
    expect(leaveRoom(editing)).toMatchObject({ automation: null, editing: null });
  });

  // Contract B19, B31: `최근 7일` is a page of the 개요 tab, kept there while another tab is in front; its `‹`, the head's
  // counts and leaving the room close it.
  it("stands 최근 7일 in the 개요 tab, closed by its ‹, the head's counts and leaving the room", () => {
    const room = openBot(DESK_ROOM_CLOSED, "b1");
    const page = openPage(openThread(room, 12, "b1"), "week");
    expect(page).toMatchObject({ tab: "overview", page: "week", shelf: { thread: 12 } });
    expect(rightSide(page, false)).toBe("glance");
    expect(openThread(page, 3).page, "the 개요 tab keeps it").toBe("week");
    for (const moved of [closePage(page), openBot(page, "b2"), leaveRoom(page), toTop(page)]) expect(moved.page).toBeNull();
    // The head's counts bring the 개요 tab forward at its top each time, wherever it was scrolled to.
    expect(toTop(toTop(openThread(room, 12)))).toMatchObject({ tab: "overview", top: room.top + 2, shown: true });
  });

  // Doop 12-04 ⑨, 3: a thread's 파일 lists a project's folder in the left's tree column, toggled.
  it("lists a project's folder from a thread's 파일, beside a session or the desk's tabs", () => {
    const replies = openThread(DESK_ROOM_CLOSED, 12);
    const open = toggleProjectFiles(replies, "ws-app", 0);
    expect(open.left).toEqual({ session: null, tree: { project: "ws-app" }, expanded: false, views: false, opened: [], cleared: [], opener: "content" });
    expect(toggleProjectFiles(open, "ws-docs", 0).left?.tree, "another project switches").toEqual({ project: "ws-docs" });
    // A left the tree alone opened, with no tab, folds with it (operator, thread #94, 2026-12-11), the room's own as a
    // thread's; one the operator opened keeps its list in the column the tree gives back (operator decision 2026-12-09,
    // thread #66).
    expect(toggleProjectFiles(open, "ws-app", 0).left, "the same project closes it").toBeNull();
    const own = toggleProjectFiles(DESK_ROOM_CLOSED, "ws-app", 0);
    expect(toggleProjectFiles(own, "ws-app", 0).left, "the room's own left, with no list and no tab, folds").toBeNull();
    expect(toggleProjectFiles(open, "ws-app", 2).left).toEqual({ session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" });
    expect(toggleProjectFiles(DESK_ROOM_CLOSED, "ws-app", 0), "the room's own tree stands in 파일").toMatchObject({ thread: null, tab: "files", left: { tree: { project: "ws-app" } } });
    const settings = openSettings(DESK_ROOM_CLOSED, { id: "hide" });
    expect(toggleProjectFiles(settings, "ws-app", 0), "the bot settings have none").toBe(settings);
    const beside = toggleProjectFiles(openSession(replies, "p4"), "ws-app", 0);
    expect(beside.left, "beside a session").toEqual({ session: { pane: "p4", terminal: true }, tree: { project: "ws-app" }, expanded: false, views: false, opened: ["p4"], cleared: [], opener: "content" });
    expect(toggleProjectFiles(beside, "ws-app", 0).left?.session, "closing it keeps the session").toEqual({ pane: "p4", terminal: true });
  });

  // Mission-152: every way into a thread's 파일 (its list column head, the folded rail, the head row, ⇧⌘E) acts by one rule.
  it("decides a thread's 파일 press by its projects: none dimmed, one at once, several remembered or picked, a shown tree closed", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12);
    expect(threadFilesPress(thread, [])).toEqual({ kind: "none" });
    expect(threadFilesPress(thread, ["ws-app"])).toEqual({ kind: "toggle", project: "ws-app" });
    expect(threadFilesPress(thread, ["ws-app", "ws-docs"]), "several and none remembered: the pick").toEqual({ kind: "pick" });
    // The pick opens a project, and the thread remembers it: the next press opens it at once, after the tree closed too.
    const picked = toggleProjectFiles(thread, "ws-docs", 0);
    expect(threadFilesPress(picked, ["ws-app", "ws-docs"]), "the tree shown closes").toEqual({ kind: "toggle", project: "ws-docs" });
    const closed = toggleProjectFiles(picked, "ws-docs", 0);
    expect(closed.left).toBeNull();
    expect(threadPick(closed, ["ws-app", "ws-docs"])).toBe("ws-docs");
    expect(threadFilesPress(closed, ["ws-app", "ws-docs"]), "remembered").toEqual({ kind: "toggle", project: "ws-docs" });
    // A remembered project no longer listed asks again; another thread remembers its own; leaving the room forgets them.
    expect(threadFilesPress(closed, ["ws-app", "ws-web"])).toEqual({ kind: "pick" });
    const other = openThread(closed, 13);
    expect(threadFilesPress(other, ["ws-app", "ws-docs"]), "thread 13 remembers nothing").toEqual({ kind: "pick" });
    expect(threadFilesPress(openThread(other, 12), ["ws-app", "ws-docs"]), "back on thread 12").toEqual({ kind: "toggle", project: "ws-docs" });
    expect(threadPick(leaveRoom(closed), ["ws-docs"])).toBeNull();
  });

  it("brings the 스레드 tab's list back when the thread closes", () => {
    expect(rightSide(closeThread(openThread(DESK_ROOM_CLOSED, 3)), false)).toBe("threads");
  });
});

// The review's S1: once a gone session runs again in another pane, the left itself is that pane, so every action of the panel reaches it.
describe("the room after a gone session runs again", () => {
  // Review round 1, R1: a session and its tree kept for thread 3 came back on the gone pane after a resume made while
  // thread 12 stood in front, `moved` not changing again on the way back.
  it("moves a kept thread's session and tree to the live pane too, so the thread comes back on it", () => {
    for (const [gone, live] of [["w1:p9", "w1:p20"], ["remote:mini:pane:h1:p9", "remote:mini:pane:h1:p20"]] as const) {
      const reading = toggleExplorer(openSession(openThread(DESK_ROOM_CLOSED, 3), gone));
      const away = openThread(reading, 12);
      const followed = followMoved(away, [{ pane_id: gone, live_pane_id: live }]);
      expect(openThread(followed, 3).left).toEqual({ session: { pane: live, terminal: false }, tree: { pane: live }, expanded: false, views: false, opened: [live], cleared: [], opener: "content" });
      expect(followMoved(followed, [{ pane_id: gone, live_pane_id: live }])).toBe(followed);
    }
  });

  it("moves the session at the left to the live pane", () => {
    const moved = [{ pane_id: "w1:p9", live_pane_id: "w1:p20" }];
    const room: DeskRoomWindow = { ...DESK_ROOM_CLOSED, left: { session: { pane: "w1:p9", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" }, answer: "w1:p9" };
    expect(followMoved(room, moved)).toEqual({ ...room, left: { session: { pane: "w1:p20", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" }, answer: null });
    // Another pane, or no pair, leaves the very same room.
    const other: DeskRoomWindow = { ...DESK_ROOM_CLOSED, left: { session: { pane: "w1:p3", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" } };
    expect(followMoved(other, moved)).toBe(other);
    expect(followMoved(room, [])).toBe(room);
  });
});

describe("rightSide", () => {
  it("is the bot settings over the panel, else its tab in front, else nothing while folded; never a session", () => {
    expect(rightSide(DESK_ROOM_CLOSED, false)).toBe("glance");
    expect(rightSide(openSession(DESK_ROOM_CLOSED, "p1"), false)).toBe("files");
    expect(rightSide(openSession(DESK_ROOM_CLOSED, "p1"), true)).toBeNull();
    expect(rightSide(selectTab(DESK_ROOM_CLOSED, "threads"), false)).toBe("threads");
    expect(rightSide(openThread(DESK_ROOM_CLOSED, 4), false)).toBe("thread");
    expect(rightSide(openStart(DESK_ROOM_CLOSED, { conversation: 1, item: 2 }), false)).toBe("start");
    expect(rightSide(selectTab(DESK_ROOM_CLOSED, "automations"), false)).toBe("automations");
    expect(rightSide(openSettings(openThread(DESK_ROOM_CLOSED, 4), { id: "hide" }), false)).toBe("settings");
  });
});

describe("deskFindPlace", () => {
  it("finds in the thread with the keyboard at the right, in the session with it at the left, else in the bot's conversation", () => {
    const room = openSession(openThread(DESK_ROOM_CLOSED, 12), "p4");
    expect(deskFindPlace(room, "side", 99)).toEqual({ bot: { thread: 12 } });
    expect(deskFindPlace(room, "left", 99)).toEqual({ session: "p4" });
    expect(deskFindPlace(room, null, 99)).toEqual({ bot: { thread: 99 } });
    expect(deskFindPlace(openThread(DESK_ROOM_CLOSED, 12), "left", null), "a bot never talked to").toEqual({ bot: { room: DESK_ROOM_CLOSED.bot } });
  });
});

// Operator decision 2026-12-09, thread #66 (Doop IU3tK-WzHi page rDxwRPDU0I) and mission-141 decisions D-B, D-C: a
// thread's left holds its list in the column, opens and folds from the head's panel toggle, and remembers what it
// opened and cleared, per thread.
describe("a thread's left with its list", () => {
  it("opens on the list from the panel toggle or ⌘E with nothing in it yet, and folds again; the room's own desk only on a tab", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12);
    const open = toggleLeft(thread, 0);
    expect(open.left).toEqual({ session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "operator" });
    // Opened by the operator, the list stands with no tab and no tree.
    expect(deskShown(open, 0)).toBe(true);
    expect(deskShown(showDesk(DESK_ROOM_CLOSED), 0), "the room's own desk has no list").toBe(false);
    expect(toggleLeft(open, 0).left).toBeNull();
    expect(toggleLeft(DESK_ROOM_CLOSED, 0), "the room's own desk is 파일, with a tab or none").toMatchObject({ tab: "files", left: null, shown: true });
  });

  // Operator, thread #94, 2026-12-11: a thread's left opened for what it showed folds once its last tab closes and it
  // shows nothing else; one the operator opened, or showing a session, a tree or 볼 것 all, stays.
  it("folds a left opened for a tab once its last tab closes, and keeps one the operator opened or one that shows something else", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12);
    const forTab = showDesk(thread);
    expect([deskShown(forTab, 1), deskShown(forTab, 0)], "a left opened for a tab shows nothing without one").toEqual([true, false]);
    expect(closeLastTab(forTab).left).toBeNull();
    const asked = showDesk(toggleLeft(thread, 0));
    expect(closeLastTab(asked)).toBe(asked);
    for (const holds of [openSession(thread, "p4"), showViews(forTab), toggleProjectFiles(forTab, "ws-app", 0)]) expect(closeLastTab(holds)).toBe(holds);
    // Its session or 볼 것 all giving way to the tab, the tab is what it shows, so the tab closing folds it.
    expect(closeLastTab(showDesk(openSession(thread, "p4"))).left).toBeNull();
    // A left waiting for its tab, toggled, is the operator's: it stands at once on its list.
    expect(toggleLeft(forTab, 0).left).toMatchObject({ opener: "operator" });
    // 파일 closing on a left that holds nothing else folds it, the operator's giving the column back to its list.
    expect(toggleProjectFiles(toggleProjectFiles(thread, "ws-app", 0), "ws-app", 0).left).toBeNull();
    expect(toggleProjectFiles(toggleProjectFiles(toggleLeft(thread, 0), "ws-app", 0), "ws-app", 0).left).toMatchObject({ tree: null, opener: "operator" });
  });

  it("shows 볼 것 all in the content in place of a session, and gives it back to a session or the desk", () => {
    const reading = openSession(openThread(DESK_ROOM_CLOSED, 12), "p4", { answer: true });
    const all = showViews(reading);
    expect(all.left).toMatchObject({ session: null, views: true, opened: ["p4"] });
    expect(all.answer, "the session's box no longer stands").toBeNull();
    expect(showViews(all)).toBe(all);
    expect(openSession(all, "p5").left).toMatchObject({ session: { pane: "p5" }, views: false });
    expect(showDesk(all).left).toMatchObject({ session: null, views: false });
  });

  it("remembers the sessions opened at the left, newest last and each once, the oldest let go past sixteen", () => {
    let room = openThread(DESK_ROOM_CLOSED, 12);
    for (const pane of ["p1", "p2", "p1"]) room = openSession(room, pane);
    expect(room.left?.opened).toEqual(["p2", "p1"]);
    for (let n = 0; n < 20; n += 1) room = openSession(room, `w${n}`);
    expect(room.left?.opened).toHaveLength(16);
    expect(room.left?.opened[0]).toBe("w4");
    // A resumed session's pane follows in what the left remembers, as its session does.
    const moved = followMoved(room, [{ pane_id: "w19", live_pane_id: "w99" }]);
    expect(moved.left?.opened.at(-1)).toBe("w99");
  });

  it("keeps the lines cleared with ×, each once, with the thread's left, and forgets them when the window leaves the room", () => {
    const open = toggleLeft(openThread(DESK_ROOM_CLOSED, 12), 0);
    const cleared = clearFromList(clearFromList(open, "session:p4"), "view:seen:v1");
    expect(cleared.left?.cleared).toEqual(["session:p4", "view:seen:v1"]);
    expect(clearFromList(cleared, "session:p4")).toBe(cleared);
    expect(openThread(openThread(cleared, 3), 12).left?.cleared, "another thread and back").toEqual(["session:p4", "view:seen:v1"]);
    expect(leaveRoom(cleared).kept).toEqual([]);
    expect(clearFromList(openThread(DESK_ROOM_CLOSED, 12), "session:p4").left, "no left, no line to clear").toBeNull();
    // A cleared View that changed since is let go (decision D-E); other lines stay.
    expect(forgetFromList(cleared, ["view:seen:v1"]).left?.cleared).toEqual(["session:p4"]);
    expect(forgetFromList(cleared, ["view:other"])).toBe(cleared);
  });

  it("shrinks a thread to its strip in a room too narrow for both floors, the left taking the rest (frame 2, 좁은 창)", () => {
    const fresh = { view_width: null, session_width: null };
    expect(roomWidths(600, 0, fresh, true, true, 48)).toMatchObject({ session: 48, view: 552, panelCovers: true, stripped: true, sessionFloats: false });
    expect(roomWidths(360, 340, fresh, true, true, 48), "over the sidebar too").toMatchObject({ session: 48, view: 652, stripped: true });
    expect(roomWidths(600, 0, fresh, true, true), "a side with no strip covers as before").toMatchObject({ panelCovers: true, stripped: false });
    expect(roomWidths(1400, 0, fresh, true, true, 48), "a wide room keeps the thread").toMatchObject({ stripped: false, panelCovers: false });
    expect(roomWidths(600, 0, fresh, true, false, 48), "no left, no strip").toMatchObject({ stripped: false });
  });

  // mission-168 (frame 1): the panel starts at half the room; a width the operator dragged is kept as dragged, its floor
  // holding, and a room too narrow for the panel beside the conversation's floor has it float over the conversation.
  it("starts the panel at half the room, keeps a dragged width, and floats it over a conversation it would squeeze", () => {
    const fresh = { view_width: null, session_width: null };
    expect(roomWidths(1200, 0, fresh, true)).toMatchObject({ session: 600, sessionFloats: false });
    expect(roomWidths(1600, 0, fresh, true), "half of whatever the room is").toMatchObject({ session: 800, sessionFloats: false });
    expect(roomWidths(1200, 0, { view_width: null, session_width: 480 }, true), "a dragged width").toMatchObject({ session: 480 });
    expect(roomWidths(600, 0, fresh, true), "no narrower than its floor").toMatchObject({ session: 360, sessionFloats: true });
    expect(roomWidths(820, 0, fresh, true), "the conversation under its floor beside half the room").toMatchObject({ session: 410, sessionFloats: true });
    expect(roomWidths(1200, 0, fresh, false).session, "a folded panel takes nothing").toBe(0);
  });

  // Operator decision 2026-12-17 (mockup views-right), mission-168: the room never covers the conversation being talked in.
  // The conversation's desk is the 파일 tab; a thread's, and one beside its session or tree, stand at the left; the bot's
  // work moves nothing but 개요; what the operator opens from the conversation brings 파일 in front.
  it("stands the conversation's desk in 파일, a thread's at the left, and lets the bot's opens move only 개요", () => {
    const shown = showDesk(DESK_ROOM_CLOSED);
    expect([filesShown(shown), deskShown(shown, 1), shown.shown]).toEqual([true, true, true]);
    expect(filesShown(showDesk(openThread(DESK_ROOM_CLOSED, 4))), "a thread's desk").toBe(false);

    // A thread opened over it keeps it, and 파일 brings it back as it was; the thread waits on 스레드's shelf.
    const back = selectTab(openThread(shown, 4), "files");
    expect(back).toMatchObject({ tab: "files", thread: null, shelf: { thread: 4 }, left: shown.left });

    // The bot settings, an automation and a new thread fold it, its tabs kept on the desk.
    expect(openSettings(shown, { id: "hide" }).left).toBeNull();
    expect(openAutomationSide(shown, "auto-1").left).toBeNull();
    expect(openStart(shown, { conversation: 1, item: 2 }).left).toBeNull();

    // The bot's open moves 개요 to 파일 and nothing else, a folded panel staying folded; one the operator makes takes the panel.
    const settings = openSettings(DESK_ROOM_CLOSED, { id: "hide" });
    expect(agentShowDesk(settings)).toBe(settings);
    const writing = openStart(DESK_ROOM_CLOSED, { conversation: 1, item: 2 });
    expect(agentShowDesk(writing)).toBe(writing);
    const listing = selectTab(DESK_ROOM_CLOSED, "threads");
    expect(agentShowDesk(listing), "the 스레드 tab stays").toBe(listing);
    expect(agentShowDesk(DESK_ROOM_CLOSED)).toMatchObject({ tab: "files", shown: false });
    expect(showDesk(settings)).toMatchObject({ settings: null, tab: "files", shown: true });
  });

  // Operator decision 2026-12-18 (mockup views-unify), mission-168: the conversation's whole left (its tabs, a project's
  // tree, a session) stands in 파일; a thread's stays at the left; another tab or what comes over the panel folds it and
  // 파일 gives it back.
  it("stands the conversation's whole left in 파일, keeps it under another tab and gives it back", () => {
    const session = openSession(DESK_ROOM_CLOSED, "p1");
    const tree = toggleProjectFiles(DESK_ROOM_CLOSED, "repo", 0);
    for (const room of [session, tree, showDesk(tree), openSession(showDesk(DESK_ROOM_CLOSED), "p1")]) expect(filesShown(room)).toBe(true);
    expect(openSession(openThread(DESK_ROOM_CLOSED, 4), "p1"), "a thread's session").toMatchObject({ tab: "threads", thread: 4, left: { session: { pane: "p1" } } });

    const start = { conversation: 1, item: 2 };
    for (const over of [selectTab(session, "overview"), selectTab(session, "automations"), openSettings(session, { id: "hide" }), openAutomationSide(session, "auto-1"), openStart(session, start), openThread(session, 4)]) {
      expect(over.left?.session, "folded under what came").toBeUndefined();
      expect(selectTab(over, "files").left?.session).toEqual({ pane: "p1", terminal: true });
    }
    expect(selectTab(sentStart(openStart(tree, start), start, 9), "files").left?.tree, "a new thread sent, then 파일 again").toEqual({ project: "repo" });
    // Its ✕ takes the session away and gives the panel back to the tab it came over; 파일 then shows the desk's tabs alone.
    expect(hideDesk(session)).toMatchObject({ tab: "overview", back: null });
    expect(selectTab(hideDesk(session), "files").left?.session).toBeNull();
    // ⌘E brings 파일 in front, and pressed there 개요 comes back.
    expect(toggleLeft(DESK_ROOM_CLOSED, 0)).toMatchObject({ tab: "files", shown: true });
    expect(toggleLeft(tree, 0)).toMatchObject({ tab: "overview", left: null });
    expect(toggleLeft(toggleLeft(tree, 0), 0).left?.tree).toEqual({ project: "repo" });
  });
});

// mission-168 (Doop RoomPanelTabs, frames 1, 17, 20): the right panel's named tabs, which one a press opens in, the 스레드
// tab keeping its thread while another is in front, the fold and the narrow rule, and the tab a room comes back on.
describe("the panel's tabs", () => {
  it("opens each kind in one tab: a thread, a new thread and the talk from outside in 스레드, the conversation's desk in 파일, an automation in 자동화", () => {
    expect([tabFor("thread", "room"), tabFor("start", "room"), tabFor("outside", "room"), tabFor("desk", "room"), tabFor("automation", "room"), tabFor("overview", "room")]).toEqual(["threads", "threads", "threads", "files", "automations", "overview"]);
    expect(openThread(DESK_ROOM_CLOSED, 4).tab).toBe("threads");
    expect(openSession(DESK_ROOM_CLOSED, "p1").tab).toBe("files");
    expect(openOutside(DESK_ROOM_CLOSED)).toMatchObject({ tab: "threads", shown: true });
    // A session a thread names stands at that thread's left, and moves no tab.
    expect(openSession(openThread(DESK_ROOM_CLOSED, 4), "p1").tab).toBe("threads");
  });

  // Frame 20: 탭을 바꿔도 스레드는 그대로.
  it("keeps the 스레드 tab's thread, its left and its new thread while another tab is in front", () => {
    const thread = showDesk(openThread(DESK_ROOM_CLOSED, 4));
    const away = selectTab(thread, "overview");
    expect(away).toMatchObject({ tab: "overview", thread: null, left: null, shelf: { thread: 4, start: null } });
    expect(selectTab(away, "threads")).toMatchObject({ tab: "threads", thread: 4, shelf: null, left: thread.left });
    const start = { conversation: 1, item: 2 };
    const writing = selectTab(openStart(DESK_ROOM_CLOSED, start), "files");
    expect(writing).toMatchObject({ thread: null, start: null, shelf: { thread: null, start } });
    expect(selectTab(writing, "threads")).toMatchObject({ start, shelf: null });
    expect(sentStart(writing, start, 9).shelf, "sent while set aside, the thread takes its place").toEqual({ thread: 9, start: null });
    expect(selectTab(thread, "threads")).toBe(thread);
    // A thread that goes leaves the shelf too; another one's going leaves it.
    expect(closeThread(away, false, 4).shelf).toBeNull();
    expect(closeThread(away, false, 7)).toBe(away);
    // 개요's outside rows list their talk in 스레드, the thread there going back to the list, at its top.
    const scrolled = leaveThreadsList(thread, "hide", { find: "썸네일", scroll: 300 });
    expect(openOutside(scrolled)).toMatchObject({ tab: "threads", thread: null, shelf: null, threadsList: { find: "", scroll: 0 } });
  });

  // Frame 20: ‹ comes back to the list where it was left, a tab switch in between too; another room's starts at its top.
  it("keeps where the 스레드 tab's list was left across a thread opened over it and another tab", () => {
    const left = leaveThreadsList(selectTab(DESK_ROOM_CLOSED, "threads"), "hide", { find: "썸네일", scroll: 300 });
    expect(leaveThreadsList(left, "hide", { find: "썸네일", scroll: 300 })).toBe(left);
    // A list leaving as another bot's room came in front keeps nothing there: that room's list starts at its top.
    expect(leaveThreadsList(openBot(left, "b2"), "hide", { find: "썸네일", scroll: 300 }).threadsList).toEqual({ find: "", scroll: 0 });
    const back = closeThread(selectTab(selectTab(openThread(left, 4), "files"), "threads"), true);
    expect(back).toMatchObject({ tab: "threads", thread: null, threadsList: { find: "썸네일", scroll: 300 } });
    expect(openBot(back, "b2").threadsList).toEqual({ find: "", scroll: 0 });
  });

  // Operator 2026-12-22: 스레드 pressed over its own open thread gives the list, as its ‹ does.
  it("goes back to a tab's first view when the tab in front is pressed again", () => {
    const listed = leaveThreadsList(selectTab(DESK_ROOM_CLOSED, "threads"), "hide", { find: "썸네일", scroll: 300 });
    const thread = openThread(listed, 4);
    expect(pressTab(thread, "threads")).toMatchObject({ tab: "threads", thread: null, shelf: null, threadsList: { find: "썸네일", scroll: 300 } });
    expect(pressTab({ ...thread, shown: false }, "threads"), "a thread the core brought back").toMatchObject({ thread: null, shown: true });
    expect(pressTab(openStart(listed, { conversation: 1, item: 2 }), "threads")).toMatchObject({ tab: "threads", start: null });
    expect(pressTab(openAutomationSide(DESK_ROOM_CLOSED, "a7"), "automations")).toMatchObject({ tab: "automations", automation: null });
    expect(pressTab(openPage(DESK_ROOM_CLOSED, "week"), "overview")).toMatchObject({ tab: "overview", page: null });
    // From another tab the first press only brings the thread back.
    const back = pressTab(pressTab(thread, "files"), "threads");
    expect(back).toMatchObject({ tab: "threads", thread: 4 });
    // A picture over the thread is what the press puts away.
    const picture = showPicture(thread, { from: "room", images: [{ src: "data:image/png;base64,AA", name: "a.png" }], at: 0 });
    expect(pressTab(picture, "threads")).toMatchObject({ thread: 4, picture: null });
  });

  it("folds as the core keeps it until something opens in it, and stands over a narrow room only once something does", () => {
    expect(panelFolded(DESK_ROOM_CLOSED, false, false)).toBe(false);
    expect(panelFolded(DESK_ROOM_CLOSED, true, false)).toBe(true);
    expect(panelFolded(DESK_ROOM_CLOSED, false, true), "a narrow room starts with the conversation alone").toBe(true);
    for (const opened of [openThread(DESK_ROOM_CLOSED, 4), openSession(DESK_ROOM_CLOSED, "p1"), selectTab(DESK_ROOM_CLOSED, "automations"), toTop(DESK_ROOM_CLOSED), openSettings(DESK_ROOM_CLOSED, { id: "hide" })]) {
      expect([panelFolded(opened, true, false), panelFolded(opened, false, true)]).toEqual([false, false]);
      const away = showPanel(opened, false);
      expect([panelFolded(away, true, false), panelFolded(away, false, true), panelFolded(away, false, false)], "its ▯ or ✕").toEqual([true, true, false]);
    }
    expect(leaveRoom(showPanel(openThread(DESK_ROOM_CLOSED, 4), false)).shown, "leaving the room keeps it as it stood").toBe(false);
    expect(leaveRoom(openThread(DESK_ROOM_CLOSED, 4)).shown).toBe(true);
  });

  // The core keeps the tab with the room's side (`DeskBotSide.tab`), so a room comes back on it after another bot's room and a restart.
  it("comes back on the tab and thread the core keeps, an older Hide's thread on 스레드", () => {
    expect(openBot(DESK_ROOM_CLOSED, "b1", { tab: "files" })).toMatchObject({ bot: "b1", tab: "files", thread: null });
    expect(openBot(DESK_ROOM_CLOSED, "b1", { tab: "threads", thread: 4 })).toMatchObject({ tab: "threads", thread: 4 });
    expect(openBot(DESK_ROOM_CLOSED, "b1", { thread: 4 }), "an older Hide's side").toMatchObject({ tab: "threads", thread: 4 });
    expect(openBot(DESK_ROOM_CLOSED, "b1", {})).toMatchObject({ tab: "overview", thread: null });
    expect(openBot(selectTab(openThread(DESK_ROOM_CLOSED, 4), "automations"), "b1"), "another bot's room starts afresh").toMatchObject({ tab: "overview", shelf: null, automation: null });
    expect(keptRoom(DESK_ROOM_CLOSED, { tab: "automations" })).toMatchObject({ tab: "automations", thread: null });
    expect(keptRoom(DESK_ROOM_CLOSED, { thread: 4 })).toMatchObject({ tab: "threads", thread: 4 });
    expect(toTab(DESK_ROOM_CLOSED, "overview")).toBe(DESK_ROOM_CLOSED);
  });
});

// mission-168, design.md Where a press opens (frame 13): one rule, `tabFor`, says where a press lands by what it opens and
// where it was pressed; ✕ on what 파일 took gives the panel back; the 파일 tab's explorer unfolds one project at a time.
describe("where a press opens", () => {
  const picture = { from: "thread" as const, images: [{ src: "data:image/png;base64,AA", name: "shot.png" }], at: 0 };

  it("opens a message's picture beside where it was pressed, anything else in 파일 from the room and at the thread's left from a thread", () => {
    expect([tabFor("desk", "room"), tabFor("desk", "thread")]).toEqual(["files", "left"]);
    expect([tabFor("thread", "thread"), tabFor("overview", "thread")]).toEqual(["threads", "overview"]);
    const thread = openThread(DESK_ROOM_CLOSED, 4);
    expect([pressPlace(DESK_ROOM_CLOSED), pressPlace(thread), pressPlace(openStart(DESK_ROOM_CLOSED, { conversation: 1, item: 2 }))]).toEqual(["room", "thread", "thread"]);
    // Rule 1: a thread's picture alone changes; one from the conversation shows the panel it stands in, folded or not.
    expect(showPicture(thread, picture)).toEqual({ ...thread, picture });
    expect(showPicture(showPicture(thread, picture), null)).toEqual(thread);
    const shot = { ...picture, from: "room" as const };
    expect(showPicture({ ...DESK_ROOM_CLOSED, shown: false }, shot)).toEqual({ ...DESK_ROOM_CLOSED, shown: true, picture: shot });
    // Rule 2: from a thread the left takes it and the thread stays; pressed in the conversation over a thread, 파일 does.
    expect(takeRight(thread)).toBe(thread);
    expect(takeRight(thread, "room")).toMatchObject({ tab: "files", thread: null, shelf: { thread: 4 }, back: "threads", shown: true });
    // Rule 3: a row of the 파일 tab's own list opens inside it, keeping the tab it came over.
    const files = takeRight(DESK_ROOM_CLOSED);
    expect(takeRight(files)).toBe(files);
    // What the operator opens next takes the picture's place; what the bot opens by itself leaves it.
    expect(showDesk(showPicture(thread, picture))).toEqual(showDesk(thread));
    expect(showDesk(showPicture(files, shot))).toEqual(showDesk(files));
    expect(agentShowDesk(showPicture(thread, picture)).picture).toEqual(picture);
    // Leaving the room or another bot's room closes the picture.
    expect(leaveRoom(showPicture(thread, picture)).picture).toBeNull();
    expect(openBot(showPicture(thread, picture), "b2").picture).toBeNull();
  });

  it("gives the panel back to the tab an open came over when 파일's last tab or its session closes, and not when the operator chose 파일", () => {
    const opened = takeRight(DESK_ROOM_CLOSED);
    expect(opened).toMatchObject({ tab: "files", back: "overview" });
    expect(closeLastTab(opened)).toMatchObject({ tab: "overview", back: null });
    const session = openSession(selectTab(DESK_ROOM_CLOSED, "automations"), "p1");
    expect(session).toMatchObject({ tab: "files", back: "automations" });
    expect(closeLastTab(session), "a session still stands").toBe(session);
    expect(hideDesk(session)).toMatchObject({ tab: "automations", back: null });
    // Chosen by its tab, 파일 stays on its explorer when its last tab closes.
    const chosen = takeRight(selectTab(DESK_ROOM_CLOSED, "files"));
    expect(chosen.back).toBeNull();
    expect(closeLastTab(chosen)).toBe(chosen);
    // Another tab chosen since forgets where the open came from.
    expect(selectTab(selectTab(opened, "threads"), "files").back).toBeNull();
  });

  it("unfolds the bot's start folder in 파일's explorer until the operator folds or unfolds a project, one at a time", () => {
    const files = selectTab(DESK_ROOM_CLOSED, "files");
    expect([filesProject(files, "start"), filesProject(files, null)]).toEqual(["start", null]);
    const other = toggleFilesProject(files, "other", "start");
    expect([filesProject(other, "start"), other.left?.tree]).toEqual(["other", { project: "other" }]);
    const none = toggleFilesProject(other, "other", "start");
    expect(filesProject(none, "start"), "the operator folded the one unfolded").toBeNull();
    expect(filesProject(toggleFilesProject(files, "start", "start"), "start"), "the start folder folded").toBeNull();
    // Kept across the tabs, and let go with the room.
    expect(filesProject(selectTab(selectTab(other, "overview"), "files"), "start")).toBe("other");
    expect(filesProject(selectTab(leaveRoom(other), "files"), "start")).toBe("start");
  });
});
