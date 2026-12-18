import { describe, expect, it } from "vitest";
import { deskThread } from "./deskFront";
import { agentShowDesk, clearFromList, closeLastTab, closeSide, DESK_ROOM_CLOSED, deskAtRight, deskFindPlace, type DeskRoomWindow, deskShown, editAutomationOver, endTerminal, followMoved, forgetFromList, hideDesk, leaveRoom, leftSession, namesView, openAutomationSide, openBot, activeBox, openPage, openSession, openSettings, openStart, openThread, outputNamed, putConversationAway, rightSide, roomWidths, sentStart, showDesk, showStart, showViews, takeAnswer, takeKeyboard, takeSeek, threadFilesPress, threadPick, toggleExpanded, toggleExplorer, toggleLeft, toggleProjectFiles, toggleTerminal, toTop, enterBox } from "./deskRoom";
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
    // From 개요 too: 개요 stays at the right.
    expect(rightSide(openSession(DESK_ROOM_CLOSED, "p4"), false)).toBe("glance");
    // Closing the left leaves the thread; closing the thread leaves the room's own left.
    expect(hideDesk(open)).toMatchObject({ thread: 12, left: null });
    expect(closeSide(open)).toMatchObject({ thread: null, left: null });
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
    for (const holds of [openSession(DESK_ROOM_CLOSED, "p1"), toggleProjectFiles(DESK_ROOM_CLOSED, "ws-app", 0)]) expect(closeLastTab(holds)).toBe(holds);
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
    expect(roomWidths(380, 340, fresh, true)).toMatchObject({ session: 380 });
    expect(roomWidths(380, 0, fresh, true, true)).toMatchObject({ session: 360, panelCovers: true });
    // A wide window, first or dragged widths, draws the same with the desk shown.
    expect(roomWidths(1600, 0, stored, true, true)).toEqual(roomWidths(1600, 0, stored, true));
    expect(roomWidths(1100, 340, fresh, true, true)).toEqual(roomWidths(1100, 340, fresh, true));
  });

  it("opens Desk's desk first over the sidebar up to the window's margin, and keeps a dragged width (Doop ③-다)", () => {
    const fresh = { view_width: null, session_width: null };
    // A 1440 window with a 340 sidebar: the panel's left edge lands at 140.
    expect(roomWidths(1100, 340, fresh, true)).toMatchObject({ session: 500, view: 800, viewMax: 940 });
    expect(roomWidths(1100, 340, fresh, false)).toMatchObject({ session: 0, view: 1300 });
    expect(roomWidths(1100, 340, { view_width: 520, session_width: null }, true)).toMatchObject({ view: 520 });
    expect(roomWidths(1100, 340, { view_width: 2000, session_width: null }, true)).toMatchObject({ view: 940 });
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
    expect(rightSide(replies, true)).toBe("thread");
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
    expect(closeSide(asked)).toMatchObject({ thread: null, box: "centre", keyboard: null });
    expect(closeSide(asked, true)).toMatchObject({ thread: null, box: "centre", keyboard: "centre" });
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
    expect(rightSide(open, true)).toBe("start");
    expect(sentStart(open, start, 13)).toMatchObject({ thread: 13, start: null, keyboard: "side" });
    const moved = openThread(open, 12);
    expect(moved.start).toBeNull();
    expect(sentStart(moved, start, 13), "the operator opened another thread meanwhile").toBe(moved);
    expect(sentStart(enterBox(open, "centre"), start, 13), "writing in the conversation, the cursor stays there").toMatchObject({ thread: 13, box: "centre", keyboard: null });
  });

  // Contract B23 (drawing 08): the message a thread started from is gone to with the side and the cursor staying; in a
  // narrow room the thread stands over the conversation, so it closes.
  it("goes to the message a thread started from, the thread staying but in a narrow room", () => {
    const start = { conversation: 99, item: 10 };
    const open = takeKeyboard(openThread(DESK_ROOM_CLOSED, 12), "side");
    expect(showStart(open, start, false), "the keyboard goes back to the box it was in").toEqual({ ...open, seek: { thread: 99, item: 10, exact: true }, keyboard: "side" });
    expect(showStart(open, start, true)).toMatchObject({ thread: null, seek: { thread: 99, item: 10, exact: true } });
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
    // The room's own left (behind 개요, the bot settings or an automation) is one of its own, the same for every bot.
    expect(closeSide(shown).left, "개요's left never opened").toBeNull();
    expect(openThread(closeSide(shown), 12).left, "the thread's left after 개요").not.toBeNull();
    expect(openBot(shown, "creator").left, "another bot's 개요 shows the room's own left").toBeNull();
    expect(openThread(shown, 3, "creator").left, "another bot's thread").toBeNull();
    expect(deskThread(closeSide(shown), null)).toBeNull();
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

  // Drawing ⑪ (operator decision 2026-12-04): the bot settings stand at the right where 개요 or a thread does, in the
  // room of the bot they edit, and `‹ 개요` (`closeSide`), every other open at the right and leaving the room close them.
  it("stands the bot settings at the right in their bot's room, closed by ‹ 개요 and every other open at the right", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12, "b1");
    const edit = openSettings(thread, { id: "b2" });
    expect(edit).toMatchObject({ bot: "b2", thread: null, settings: { id: "b2" } });
    expect(rightSide(edit, true), "a folded 개요 does not hide them").toBe("settings");
    expect(closeSide(edit)).toMatchObject({ bot: "b2", settings: null });
    // Over a folded 개요 nothing stands once they close: their way out (`actions.closeBotSettings`) unfolds it too.
    expect(rightSide(closeSide(edit), true)).toBeNull();
    expect(rightSide(closeSide(edit), false)).toBe("glance");
    for (const moved of [openThread(edit, 3), openBot(edit, "b1"), leaveRoom(edit)]) expect(moved.settings).toBeNull();
    // A session opened from the conversation takes their place, as the conversation's whole left does (operator decision 2026-12-18).
    expect(openSession(edit, "p4").settings).toBeNull();
  });

  // mission-135 bot-side-automation (operator 2026-12-07): an automation pressed inside the room stands its detail at the
  // right, as the bot settings do; `‹ 개요`, every other open at the right and leaving the room close it.
  it("stands an automation's detail at the right in the room, closed by ‹ 개요 and every other open at the right", () => {
    const thread = openThread(DESK_ROOM_CLOSED, 12, "b1");
    const detail = openAutomationSide(thread, "a7");
    expect(detail).toMatchObject({ bot: "b1", thread: null, settings: null, automation: "a7" });
    expect(rightSide(detail, true), "a folded 개요 does not hide it").toBe("automation");
    expect(openAutomationSide(detail, "a7")).toBe(detail);
    expect(rightSide(closeSide(detail), false)).toBe("glance");
    expect(openPage(detail, "week"), "a page opens only over 개요").toBe(detail);
    expect(toggleProjectFiles(detail, "ws-app", 0)).toBe(detail);
    for (const moved of [openThread(detail, 3), openSettings(detail, { id: "b1" }), openBot(detail, "b2"), leaveRoom(detail), closeSide(detail)]) expect(moved.automation).toBeNull();
    // Its 편집 stands over the bot until it is put away or the room is left.
    const editing = editAutomationOver(detail, "a7");
    expect(editing).toMatchObject({ automation: "a7", editing: "a7" });
    expect(editAutomationOver(editing, null).editing).toBeNull();
    expect(leaveRoom(editing)).toMatchObject({ automation: null, editing: null });
  });

  // Contract B17, B19, B20: 최근 7일, 모든 스레드 and 외부 대화 are pages of 개요, each in its place while nothing else stands
  // at the right; folding 개요 folds the page with it, and `‹ 개요`, every other open there and leaving the room close it.
  it("stands a page of 개요 in its place, closed by ‹ 개요 and every other open at the right", () => {
    const room = openBot(DESK_ROOM_CLOSED, "b1");
    expect(openPage(openThread(room, 12, "b1"), "threads"), "a page opens only over 개요").toMatchObject({ thread: 12, page: null });
    const page = openPage(openPage(room, "week"), "threads");
    expect([page.page, rightSide(page, false), rightSide(page, true)]).toEqual(["threads", "glance", null]);
    expect(openPage(page, "threads")).toBe(page);
    for (const moved of [openThread(page, 3), openSettings(page, { id: "b1" }), openAutomationSide(page, "a7"), openBot(page, "b2"), leaveRoom(page), closeSide(page)]) expect(moved.page).toBeNull();
    // The head's counts ask for 개요's top each time, wherever it was scrolled to.
    expect(toTop(toTop(room)).top).toBe(room.top + 2);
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
    expect(toggleProjectFiles(DESK_ROOM_CLOSED, "ws-app", 0), "개요's row lists it at the room's own left").toMatchObject({ thread: null, left: { tree: { project: "ws-app" } } });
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

  it("brings 한눈에 back when the thread closes", () => {
    expect(rightSide(closeSide(openThread(DESK_ROOM_CLOSED, 3)), false)).toBe("glance");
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
  it("is the bot settings, an automation or a thread, else 한눈에 unless folded, else nothing; never a session", () => {
    expect(rightSide(openSession(DESK_ROOM_CLOSED, "p1"), false)).toBe("glance");
    expect(rightSide(openSession(DESK_ROOM_CLOSED, "p1"), true)).toBeNull();
    expect(rightSide(DESK_ROOM_CLOSED, false)).toBe("glance");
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
    expect(toggleLeft(DESK_ROOM_CLOSED, 0), "the room's own desk with no tab opens nothing").toBe(DESK_ROOM_CLOSED);
    expect(toggleLeft(DESK_ROOM_CLOSED, 2).left, "with a tab it shows the tabs").toMatchObject({ opener: "content" });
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

  it("keeps the conversation's measure in a room with 개요 folded, the side taking what is left or floating over it (operator 2026-12-17, option B)", () => {
    // The operator's room: a 1440 window less the sidebar, a 714 right side kept from 개요 (bot-room-flicker).
    const kept = { view_width: null, session_width: 714 };
    const measure = 680;
    const wide = roomWidths(1148, 0, kept, true, false, 48, measure);
    expect(wide, "the side takes only what the measure leaves").toMatchObject({ session: 468, sessionFloats: false });
    expect(1148 - wide.session).toBeGreaterThanOrEqual(measure);
    expect(roomWidths(1600, 0, kept, true, false, 48, measure), "a room with space to spare keeps the stored width").toMatchObject({ session: 714, sessionFloats: false });
    // Too little left for the side's floor: the side floats over the conversation at its own width (option A's form).
    expect(roomWidths(1000, 0, kept, true, false, 48, measure)).toMatchObject({ session: 714, sessionFloats: true });
    // The desk opening at the left moves no edge of the side.
    expect(roomWidths(1148, 340, kept, true, true, 48, measure).session).toBe(wide.session);
    // 개요 unfolded: the side opens in 개요's place at its width, as before.
    expect(roomWidths(1148, 0, kept, true, false, 48)).toMatchObject({ session: 714, sessionFloats: false });
  });

  // Operator decision 2026-12-17 (mockup views-right): the room never covers the conversation being talked in. The
  // conversation's desk stands in 개요's place; a thread's, and one beside a session or a tree, stand at the left; the
  // bot's work moves nothing standing at the right; what the operator opens there takes the place.
  it("stands the conversation's desk in 개요's place, a thread's at the left, and lets the bot's opens move nothing at the right", () => {
    const shown = showDesk(DESK_ROOM_CLOSED);
    expect([deskAtRight(shown, 1), deskShown(shown, 1)]).toEqual([true, true]);
    expect(deskAtRight(shown, 0), "a desk with no tab yet shows nowhere").toBe(false);
    expect(deskAtRight(showDesk(openThread(DESK_ROOM_CLOSED, 4)), 1), "a thread's desk").toBe(false);

    // A thread opened over it keeps it, and closing the thread stands it again.
    const back = closeSide(openThread(shown, 4));
    expect(deskAtRight(back, 1)).toBe(true);

    // The bot settings, an automation and a new thread take the place and fold it, its tabs kept on the desk.
    expect(openSettings(shown, { id: "hide" }).left).toBeNull();
    expect(openAutomationSide(shown, "auto-1").left).toBeNull();
    expect(openStart(shown, { conversation: 1, item: 2 }).left).toBeNull();

    // The bot's open while they stand moves nothing; one the operator makes takes their place.
    const settings = openSettings(DESK_ROOM_CLOSED, { id: "hide" });
    expect(agentShowDesk(settings)).toBe(settings);
    expect(agentShowDesk(openStart(DESK_ROOM_CLOSED, { conversation: 1, item: 2 })).left).toBeNull();
    const opened = showDesk(settings);
    expect([opened.settings, deskAtRight(opened, 1)]).toEqual([null, true]);
    expect(showDesk(openPage(DESK_ROOM_CLOSED, "week")).page).toBeNull();
    // 개요 itself gives way to the bot's open, as the left did.
    expect(deskAtRight(agentShowDesk(DESK_ROOM_CLOSED), 1)).toBe(true);
  });

  // Operator decision 2026-12-18 (mockup views-unify): a project's tree and a session opened from 개요 or the conversation
  // covered the conversation at the left while the desk's tabs stood at the right. One rule: the conversation's whole
  // left stands in 개요's place; a thread's stays at the left; what comes to the right folds it and gives it back.
  it("stands the conversation's whole left in 개요's place, keeps it under what comes to the right and gives it back", () => {
    const session = openSession(DESK_ROOM_CLOSED, "p1");
    const tree = toggleProjectFiles(DESK_ROOM_CLOSED, "repo", 0);
    expect(deskAtRight(session, 0), "a session").toBe(true);
    expect(deskAtRight(tree, 0), "a project's tree").toBe(true);
    expect(deskAtRight(showDesk(tree), 1), "a file picked in the tree, beside it").toBe(true);
    expect(deskAtRight(openSession(showDesk(DESK_ROOM_CLOSED), "p1"), 1), "a session in the tabs' place").toBe(true);
    expect(deskAtRight(openSession(openThread(DESK_ROOM_CLOSED, 4), "p1"), 0), "a thread's session").toBe(false);
    expect(deskAtRight(toggleProjectFiles(openThread(DESK_ROOM_CLOSED, 4), "repo", 0), 0), "a thread's tree").toBe(false);

    // The bot settings, an automation, a new thread and a thread fold it; closing them gives it back as it was.
    const start = { conversation: 1, item: 2 };
    for (const over of [openSettings(session, { id: "hide" }), openAutomationSide(session, "auto-1"), openStart(session, start), openThread(session, 4)]) {
      expect(deskAtRight(over, 0)).toBe(false);
      expect(closeSide(over).left?.session).toEqual({ pane: "p1", terminal: true });
    }
    expect(closeSide(sentStart(openStart(tree, start), start, 9)).left?.tree, "a new thread sent, then closed").toEqual({ project: "repo" });
    // Closed with ✕, it is gone; put away with `‹ 개요` or ⌘E, only ⌘E or an open on it stands it again, as it was.
    expect(closeSide(openSettings(hideDesk(session), { id: "hide" })).left).toBeNull();
    const away = putConversationAway(tree);
    expect(away.left).toBeNull();
    expect(closeSide(openSettings(away, { id: "hide" })).left, "the settings closing go back to 개요").toBeNull();
    expect(closeSide(openThread(away, 4)).left, "a thread closing goes back to 개요").toBeNull();
    expect(toggleLeft(away, 0).left?.tree).toEqual({ project: "repo" });
    expect(toggleLeft(tree, 0).left, "⌘E puts it away").toBeNull();
    expect(showDesk(away).left?.tree, "a `파일 n` row opens beside the tree").toEqual({ project: "repo" });
    expect(toggleProjectFiles(away, "repo", 0).left?.tree, "the same `📁 파일` stands it again").toEqual({ project: "repo" });
    expect(hideDesk(toggleProjectFiles(away, "repo", 0)).kept).toEqual([]);
    // What the operator opens from the conversation takes the place of what stands there.
    const over = openSession(openSettings(DESK_ROOM_CLOSED, { id: "hide" }), "p2");
    expect([over.settings, deskAtRight(over, 0)]).toEqual([null, true]);
    expect(openSession(openPage(DESK_ROOM_CLOSED, "threads"), "p2").page).toBeNull();
  });
});
