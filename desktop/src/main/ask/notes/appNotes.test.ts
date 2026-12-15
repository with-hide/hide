import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ActResult, ActStep } from "../act/contract";
import { APP_NOTE_LIMITS, AppNotes, appNotesFile, type EndedAct } from "./appNotes";

const CHAT = { app_name: "Chat", pid: 7 };

/** Words a window showed that must never reach the file: a person, a message, a title, an address, a control named after a person. */
const PRIVATE = ["minji", "meet-me-by-the-station", "Family-room", "https://example.test/secret", "Unfriend-minji"];
const [person, message, title, address, control] = PRIVATE as [string, string, string, string, string];

const read = { readId: "r-1", readAt: 1, unit: "point" as const, app: { name: "Chat", pid: 7 }, window: { id: "w-1", title, url: address }, focus: { ref: "@r:e1", role: "textfield", name: person, value: message }, pieces: [{ role: "text", text: message, depth: 1, visible: true }], elements: [], complete: true, lists: [], dropped: {} };
const worked = (way: string): ActResult => ({ status: "ok", changed: true, via: way, observed: `${person} changed`, attempts: [{ step: way as ActStep, outcome: "verified", detail: message }], read });
const byHand: ActResult = {
  status: "needs_physical",
  changed: false,
  reason: "policy_denied",
  message: control,
  attempts: [{ step: "ax_press", outcome: "denied", detail: person }, { step: "window_event", outcome: "unsupported" }],
  physical: { kind: "press", app: "Chat", windowId: "w-1", windowTitle: title, address, label: control, key: "tab" },
  read,
};
const unseen: ActResult = { status: "refused", changed: false, code: "unconfirmed", message: person, nextAction: message };
const act = (over: Partial<EndedAct> = {}): EndedAct => ({ window: CHAT, action: "click", role: "button", result: worked("ax_press"), readMs: 0, ...over });

describe("what is known about each app", () => {
  let folder: string;
  let file: string;
  let on: boolean;
  let version: string | null;
  let ids: Record<number, string | null>;
  let logged: unknown[];
  let asked: number;
  const open = () =>
    new AppNotes({
      file,
      on: () => on,
      system: {
        identity: (window) => {
          asked += 1;
          const key = ids[window.pid] === undefined ? `app.${window.pid}` : ids[window.pid]!;
          return Promise.resolve(key === null ? null : { key, name: window.app_name });
        },
        version: () => Promise.resolve(version),
      },
      log: { event: (name, fields) => void logged.push([name, fields]) },
    });

  const stored = () => JSON.parse(fs.readFileSync(file, "utf8")) as { apps: { version: string; tries: unknown[]; reads: number[] }[] };

  beforeEach(() => {
    folder = fs.mkdtempSync(path.join(os.tmpdir(), "hide-app-notes-"));
    file = appNotesFile(folder);
    on = true;
    version = "1.0";
    ids = {};
    logged = [];
    asked = 0;
  });
  afterEach(() => fs.rmSync(folder, { recursive: true, force: true }));

  it("starts the next conversation, after a restart too, with what the earlier one found", async () => {
    const first = open();
    expect(await first.known(CHAT)).toEqual(["Nothing is noted about this app yet.", expect.stringContaining("hide app note")]);
    await first.ended(act());
    await first.ended(act({ result: byHand }));
    await first.ended(act({ result: unseen }));
    await first.ended(act({ action: "fill", role: "textarea", result: worked("set_value") }));
    for (const readMs of [900, 1_200, 8_000]) await first.ended(act({ action: "read", role: null, readMs }));
    expect(await first.keep(CHAT, "the + button opens a box; type the title there")).toBe("Chat");

    const told = (await open().known(CHAT)).join("\n");
    expect(told).toContain("may be out of date");
    expect(told).toContain('- an earlier agent noted: "the + button opens a box; type the title there"');
    expect(told).toContain("- click on a button: needed the real mouse or keyboard 1 of 3 times; showed no effect 1 of 3 times");
    // What simply worked is counted and not told.
    expect(told).not.toContain("fill on a field");
    expect(stored().apps.at(-1)).toMatchObject({ version: "1.0", tries: [{}, {}, {}, { action: "fill", kind: "field", ways: [["set_value", true]] }], reads: [900, 1_200, 8_000] });
    // Another app is told nothing of it.
    expect((await open().known({ app_name: "Calendar", pid: 9 }))[0]).toBe("Nothing is noted about this app yet.");
  });

  it("keeps no word, name, title or address of a window, whatever its results hold", async () => {
    const notes = open();
    for (const result of [worked("ax_press"), worked(person), byHand, unseen]) {
      for (const role of ["button", person, null]) await notes.ended(act({ result, role, readMs: 10 }));
    }
    const kept = fs.readFileSync(file, "utf8");
    expect(kept).toContain("ax_press");
    for (const words of PRIVATE) expect(kept).not.toContain(words);
    expect(JSON.stringify(logged)).not.toContain(person);
  });

  it("counts nothing for a refusal that says nothing of the app", async () => {
    const notes = open();
    await notes.ended(act({ result: { status: "refused", changed: false, code: "stale_ref", message: "", nextAction: "" } }));
    await notes.ended(act({ action: "read", role: null }));
    expect(fs.existsSync(file)).toBe(false);
  });

  it("holds a fixed number of apps, tries, reads and lines, the oldest going first", async () => {
    const notes = open();
    for (let pid = 1; pid <= APP_NOTE_LIMITS.apps + 2; pid += 1) await notes.ended(act({ window: { app_name: `App ${pid}`, pid } }));
    // The first two went, and one used again is the newest.
    expect(notes.list().map((app) => app.name)).not.toContain("App 2");
    await notes.ended(act({ window: { app_name: "App 3", pid: 3 } }));
    expect(notes.list()).toHaveLength(APP_NOTE_LIMITS.apps);
    expect(notes.list()[0]).toMatchObject({ name: "App 3", tries: 2 });

    for (let at = 0; at < APP_NOTE_LIMITS.tries + 5; at += 1) await notes.ended(act({ result: at < 5 ? byHand : worked("ax_press"), readMs: 100 }));
    for (let at = 1; at <= APP_NOTE_LIMITS.lines + 1; at += 1) await notes.keep(CHAT, `line ${at}`);
    // The same line left again is one line, the newest.
    await notes.keep(CHAT, "line  3 ");
    // The tries that needed the mouse came first, and went first.
    expect((await notes.known(CHAT)).join("\n")).not.toContain("real mouse");
    expect(stored().apps.at(-1)!.tries).toHaveLength(APP_NOTE_LIMITS.tries);
    expect(notes.list()[0]!.lines).toEqual(["line 3", "line 7", "line 6", "line 5", "line 4", "line 2"]);
    expect(stored().apps.at(-1)!.reads).toHaveLength(APP_NOTE_LIMITS.reads);
  });

  it("lowers what earlier versions did once the app's version changed, and says which lines are older", async () => {
    const notes = open();
    for (let at = 0; at < 30; at += 1) await notes.ended(act({ result: byHand }));
    await notes.keep(CHAT, "the old way");
    version = "2.0";
    for (let at = 0; at < 3; at += 1) await notes.ended(act());
    // A version the system did not say changes nothing.
    version = null;
    await notes.ended(act());
    const told = (await notes.known(CHAT)).join("\n");
    expect(told).toContain(`needed the real mouse or keyboard ${APP_NOTE_LIMITS.beforeUpdate} of ${APP_NOTE_LIMITS.beforeUpdate + 4} times`);
    expect(told).toContain('"the old way" (on an earlier version)');
    expect(stored().apps.at(-1)!.version).toBe("2.0");
  });

  it("reads and writes nothing while Ask with a hotkey is off", async () => {
    await open().ended(act());
    const before = fs.readFileSync(file, "utf8");
    on = false;
    asked = 0;
    const notes = open();
    await notes.ended(act());
    expect(await notes.keep(CHAT, "a line")).toBeNull();
    await notes.forget();
    expect(await notes.known(CHAT)).toEqual([]);
    expect(notes.list()).toEqual([]);
    expect(asked).toBe(0);
    expect(fs.readFileSync(file, "utf8")).toBe(before);
  });

  it("forgets one app or all of them, also behind a try still being written", async () => {
    const notes = open();
    await notes.ended(act());
    await notes.ended(act({ window: { app_name: "Calendar", pid: 9 } }));
    void notes.ended(act());
    await notes.forget("app.7");
    expect(notes.list().map((app) => app.name)).toEqual(["Calendar"]);
    await notes.forget();
    expect(open().list()).toEqual([]);
  });

  it("keeps nothing for an app the system does not name, and starts over from a file that is not its own", async () => {
    ids[7] = null;
    expect(await open().keep(CHAT, "a line")).toBeNull();
    expect(fs.existsSync(file)).toBe(false);
    ids = {};
    fs.writeFileSync(file, "{");
    const notes = open();
    expect((await notes.known(CHAT))[0]).toBe("Nothing is noted about this app yet.");
    await notes.ended(act());
    expect(open().list()).toHaveLength(1);
    expect(logged).toContainEqual(["ask.notes_file_unreadable", {}]);
  });
});
