import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ActResult } from "../act/contract";
import { APP_NOTE_LIMITS, AppNotes, appNotesFile, type EndedAct } from "./appNotes";

/** Words a window showed that must never reach the file: a person, a message, a title, an address, a control named after a person. */
const PRIVATE = ["minji", "meet-me-by-the-station", "Family-room", "https://example.test/secret", "Unfriend-minji"];
const [person, message, title, address, control] = PRIVATE as [string, string, string, string, string];

const read = { readId: "r-1", readAt: 1, unit: "point" as const, app: { name: "Chat", pid: 7 }, window: { id: "w-1", title, url: address }, focus: { ref: "@r:e1", role: "textfield", name: person, value: message }, pieces: [{ role: "text", text: message, depth: 1, visible: true }], elements: [], complete: true, lists: [], dropped: {} };
const worked: ActResult = { status: "ok", changed: true, via: "ax_press", observed: `${person} changed`, attempts: [{ step: "ax_press", outcome: "verified", detail: message }], read };
const byHand: ActResult = {
  status: "needs_physical",
  changed: false,
  reason: "policy_denied",
  message: control,
  attempts: [{ step: person, outcome: "denied", detail: person }],
  physical: { kind: "press", app: "Chat", windowId: "w-1", windowTitle: title, address, label: control, key: "tab" },
  read,
};
const unseen: ActResult = { status: "refused", changed: false, code: "unconfirmed", message: person, nextAction: message };
const act = (over: Partial<EndedAct> = {}): EndedAct => ({ app: "Chat", action: "click", role: "button", result: byHand, ...over });

describe("what is known about each app", () => {
  let folder: string;
  let file: string;
  let on: boolean;
  let logged: unknown[];
  let changes: number;
  const open = () => new AppNotes({ file, on: () => on, log: { event: (name, fields) => void logged.push([name, fields]) }, changed: () => void (changes += 1) });
  const names = (notes: AppNotes) => notes.list().map((app) => app.name);

  beforeEach(() => {
    folder = fs.mkdtempSync(path.join(os.tmpdir(), "hide-app-notes-"));
    file = appNotesFile(folder);
    on = true;
    logged = [];
    changes = 0;
  });
  afterEach(() => fs.rmSync(folder, { recursive: true, force: true }));

  it("starts the next conversation, after a restart too, with what the earlier one found", () => {
    const first = open();
    expect(first.known("Chat")).toEqual(["Nothing is noted about this app yet.", expect.stringContaining("hide app note")]);
    first.ended(act());
    first.ended(act());
    first.ended(act({ result: unseen }));
    first.ended(act({ action: "scroll", role: null, result: unseen }));
    expect(first.keep("Chat", "the + button opens a box; type the title there")).toBe(true);
    expect(first.keep("Chat", "Escape closes the box")).toBe(true);

    expect(open().known("Chat")).toEqual([
      expect.stringContaining("may be out of date"),
      '- an earlier agent noted: "Escape closes the box"',
      '- an earlier agent noted: "the + button opens a box; type the title there"',
      "- click on a button: needed the real mouse or keyboard 2 times; showed no effect once",
      "- scroll: showed no effect once",
      expect.stringContaining("hide app note"),
    ]);
    // Another app is told nothing of it.
    expect(open().known("Calendar")[0]).toBe("Nothing is noted about this app yet.");
  });

  it("keeps no word, name, title or address of a window, whatever its results hold", () => {
    const notes = open();
    for (const result of [worked, byHand, unseen]) for (const role of ["button", person, null]) notes.ended(act({ result, role }));
    const kept = fs.readFileSync(file, "utf8");
    expect(kept).toContain("button");
    for (const words of PRIVATE) expect(kept).not.toContain(words);
    expect(JSON.stringify(logged)).not.toContain(person);
  });

  it("counts nothing for an act that worked, a read, or a refusal that says nothing of the app", () => {
    const notes = open();
    notes.ended(act({ result: worked }));
    notes.ended(act({ action: "read", role: null, result: unseen }));
    notes.ended(act({ result: { status: "refused", changed: false, code: "stale_ref", message: "", nextAction: "" } }));
    expect(fs.existsSync(file)).toBe(false);
  });

  it("holds a fixed number of apps, tries and lines, the oldest going first", () => {
    const notes = open();
    for (let at = 1; at <= APP_NOTE_LIMITS.apps + 2; at += 1) notes.ended(act({ app: `App ${at}` }));
    // The first two went, and one learned about again is the newest.
    expect(names(notes)).not.toContain("App 2");
    notes.ended(act({ app: "App 3" }));
    expect(names(notes)).toHaveLength(APP_NOTE_LIMITS.apps);
    expect(notes.list()[0]).toMatchObject({ name: "App 3", tries: 2 });

    for (let at = 0; at < APP_NOTE_LIMITS.tries + 5; at += 1) notes.ended(act({ result: at < 5 ? byHand : unseen }));
    expect(notes.known("Chat")).toContain(`- click on a button: showed no effect ${APP_NOTE_LIMITS.tries} times`);
    for (let at = 1; at <= APP_NOTE_LIMITS.lines + 1; at += 1) notes.keep("Chat", `line ${at}`);
    // The same line left again is one line, the newest.
    notes.keep("Chat", "line  3 ");
    expect(notes.list()[0]!.lines).toEqual(["line 3", "line 7", "line 6", "line 5", "line 4", "line 2"]);
  });

  it("tells the kinds tried most, then last, and how many more there were", () => {
    const notes = open();
    for (const role of ["button", "link", "checkbox", "slider", "tab", "menuitem", "combobox", "button"]) notes.ended(act({ role }));
    const told = notes.known("Chat");
    expect(told.filter((line) => line.startsWith("- click on a")).map((line) => /on a (\w+)/.exec(line)![1])).toEqual(["button", "combobox", "menuitem", "tab", "slider"]);
    expect(told).toContain("- (2 more kinds of tries like these, left out)");
  });

  it("holds a file larger than its own bounds to them when it is read, and starts over from one that is not its own", () => {
    const big = (at: number) => ({ name: `App ${at}`, tries: Array.from({ length: 60 }, () => ({ action: "click", kind: "button", byHand: true })), lines: Array.from({ length: 9 }, (_, index) => `${index} ${"x".repeat(300)}`) });
    fs.writeFileSync(file, JSON.stringify({ v: 1, apps: Array.from({ length: 33 }, (_, index) => big(index)) }));
    const apps = open().list();
    expect(apps).toHaveLength(APP_NOTE_LIMITS.apps);
    expect(apps[0]).toMatchObject({ name: "App 32", tries: APP_NOTE_LIMITS.tries });
    expect(apps[0]!.lines.map((text) => [text[0], text.length])).toEqual(["8", "7", "6", "5", "4", "3"].map((first) => [first, 200]));

    fs.writeFileSync(file, "{");
    const notes = open();
    expect(notes.list()).toEqual([]);
    expect(logged).toContainEqual(["ask.notes_file_unreadable", {}]);
    notes.ended(act());
    expect(names(open())).toEqual(["Chat"]);
  });

  it("reads and writes nothing while Ask with a hotkey is off", () => {
    open().ended(act());
    const before = fs.readFileSync(file, "utf8");
    on = false;
    const notes = open();
    notes.ended(act());
    expect([notes.keep("Chat", "a line"), notes.forget(), notes.known("Chat"), notes.list()]).toEqual([false, false, [], []]);
    expect(fs.readFileSync(file, "utf8")).toBe(before);
  });

  it("forgets one app or all of them", () => {
    const notes = open();
    notes.ended(act());
    notes.ended(act({ app: "Calendar.exe" }));
    expect(notes.list()).toEqual([{ key: "Calendar.exe", name: "Calendar", tries: 1, lines: [] }, { key: "Chat", name: "Chat", tries: 1, lines: [] }]);
    expect(notes.forget("Chat")).toBe(true);
    expect(names(open())).toEqual(["Calendar"]);
    expect(notes.forget()).toBe(true);
    expect(names(open())).toEqual([]);
  });

  it("goes by what the file holds: a line or a delete that could not be written is said to have failed, and changes nothing", () => {
    const notes = open();
    notes.ended(act());
    // A folder where the next write stages its file fails it, as a full or locked disk does.
    const staging = `${file}.${process.pid}.tmp`;
    fs.mkdirSync(staging);
    expect([notes.forget(), notes.forget("Chat"), notes.keep("Calendar", "a line")]).toEqual([false, false, false]);
    notes.ended(act({ app: "Calendar" }));
    expect([names(notes), names(open()), changes]).toEqual([["Chat"], ["Chat"], 1]);
    fs.rmSync(staging, { recursive: true });
    expect([notes.forget(), names(notes), names(open()), changes]).toEqual([true, [], [], 2]);
  });
});
