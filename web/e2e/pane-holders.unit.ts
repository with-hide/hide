// Which processes a fixture's teardown ends as holders on Windows, a pane's
// and a bot's room: each one its record names by pid and start time together,
// since Windows gives a closed holder's pid to any later process.
import { expect, test } from "vitest";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { endPaneHolders } from "./pane-holders.mjs";

test("a holder's tree is ended by its pid and the start time its record holds, to the last digit", () => {
  const state = fs.mkdtempSync(path.join(os.tmpdir(), "hide-holders-"));
  try {
    const records = path.join(state, "holders", "records");
    fs.mkdirSync(records, { recursive: true });
    // A Windows start time counts 100 ns since 1601, past the integers a number holds exactly.
    fs.writeFileSync(path.join(records, "h1_p1.json"), '{"holder":{"pid":3620,"started":134409637167760647},"program":null}');
    const rooms = path.join(state, "bot-rooms");
    fs.mkdirSync(rooms);
    fs.writeFileSync(path.join(rooms, "0a1b.json"), '{"holder":{"pid":3624,"started":134409637167760649},"program":null}');
    // A room whose start was cut short names no process.
    fs.writeFileSync(path.join(rooms, "2c3d.json"), '{"holder":null,"program":null}');
    const ended: [number, string][] = [];
    endPaneHolders(state, { endTree: (pid, started) => ended.push([pid, started]) });
    expect(ended).toEqual([[3620, "134409637167760647"], [3624, "134409637167760649"]]);
  } finally {
    fs.rmSync(state, { recursive: true, force: true });
  }
});
