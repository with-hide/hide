// What OpenCode goes on with when Hide does not answer: every way its helper can fail, Hide closed, the server ended
// between two turns and in the middle of one, and a part of OpenCode's own that is gone. A throw in a prompt's hook gives
// the person's words back unsent and one around a tool stands for its result, so nothing here may throw.

import assert from "node:assert/strict";
import { renameSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import { HELPER, OpenCode, answers, calls, letters, policy, shows, sleep, until } from "./host.mjs";

const GUIDANCE = "<system-reminder>\nHIDE-GUIDANCE\n</system-reminder>";
const ALL = ["start", "session", "turn", "subagents", "prompt", "tool", "letters", "confirm"];
const everywhere = (how) => answers(Object.fromEntries(ALL.map((operation) => [operation, how])));
const lastTurn = (turn) => until(turn, () => calls("turn").at(-1)?.question.turn === turn);

/**
 * One whole turn in which Hide says nothing: the prompt goes as typed, the tools run and their results are their own.
 * What it gives is what the model read ahead of the prompt.
 */
async function goesOn(host, session = "ses_a") {
  const given = await host.prompt(session);
  host.run(session);
  for (const [tool, input] of [["shell", { command: "open report.html" }], ["write", { path: ".env" }]]) {
    assert.equal(await host.call(session, tool, input), null);
  }
  assert.deepEqual(await host.result(session), ["RESULT"]);
  host.rest(session);
  return given;
}

/** And Hide is back: the letters come and the guards hold. */
async function isBack(host, session = "ses_a") {
  letters({ "w1:p1": ["9"] });
  assert.match(await host.prompt(session), /LETTER-9\./);
  assert.equal(await host.call(session, "write", { path: ".env" }), "Not run: refused for w1:p1");
  await until("the receipt", () => calls("confirm").some((call) => call.question.letters.includes("9")));
}

function runs(pid) {
  try {
    return process.kill(pid, 0);
  } catch {
    return false;
  }
}

async function one(t, budgets) {
  const host = await OpenCode.start(t, budgets);
  policy(true);
  host.create("ses_a");
  await host.terminal("w1:p1", "ses_a");
  await shows("w1:p1", "ses_a");
  return host;
}

for (const [what, how] of Object.entries({
  "ends with a failure": { exit: 3 },
  "says nothing": { say: "" },
  "says what is no JSON": { say: "Segmentation fault" },
  "says what is no answer": { say: "[1]" },
  "says too much": { say: `{"deny":"${"x".repeat(70000)}"}` },
})) {
  test(`OpenCode goes on when the helper ${what}`, async (t) => {
    const host = await one(t);
    everywhere(how);
    assert.equal(await goesOn(host), GUIDANCE, "the pane's terminal had read it");
    assert.equal(await goesOn(host), null);
    answers({});
    await isBack(host);
    assert.ok(calls().some((call) => call.question.lost > 0), "what was lost reaches Hide's diagnostic");
  });
}

test("OpenCode goes on when the helper hangs, each time after the question's own limit", async (t) => {
  const host = await one(t, 400);
  everywhere({ hold: 30 });
  const began = Date.now();
  await goesOn(host);
  assert.equal(await goesOn(host), null);
  assert.ok(Date.now() - began < 10000, "and not after the helper's own");
  answers({});
  const hung = calls().map((call) => call.pid);
  await until("the end of every helper that hung", () => !hung.some(runs));
});

test("OpenCode goes on when the helper is gone or cannot run, and Hide's halves work again once it is there", async (t) => {
  const host = await one(t);
  renameSync(HELPER, `${HELPER}.gone`);
  try {
    assert.equal(await goesOn(host), GUIDANCE);
    writeFileSync(HELPER, "", { mode: 0o600 });
    assert.equal(await goesOn(host), null);
  } finally {
    renameSync(`${HELPER}.gone`, HELPER);
  }
  await isBack(host);
});

test("OpenCode goes on while Hide is closed, and the pane says what it shows until Hide hears it", async (t) => {
  // A prompt waits once for the pane's word to be heard, within its own limit.
  const host = await OpenCode.start(t, 3000);
  everywhere({ closed: true });
  host.create("ses_a");
  await host.terminal("w1:p1", "ses_a");
  await until("the first word", () => calls("session").length > 0);
  assert.equal(await goesOn(host), null);
  // Hide is there again, and the prompt goes while the guidance it missed is still being read.
  const read = calls("start").length;
  answers({ start: { hold: 0.5 } });
  await until("the word Hide heard", () => calls("session").at(-1).pane === "w1:p1");
  await until("the guidance being read", () => calls("start").length > read);
  letters({ "w1:p1": ["9"] });
  assert.match(await host.prompt("ses_a"), /HIDE-GUIDANCE[^]*LETTER-9\./);
});

test("a turn's end no helper answered is told again, and one Hide answered is told once", async (t) => {
  const host = await one(t);
  host.run("ses_a");
  await lastTurn("working");
  answers({ turn: { exit: 3 } });
  host.rest("ses_a");
  await lastTurn("done");
  answers({});
  const missed = calls("turn").length;
  await until("the turn told again", () => calls("turn").length > missed);
  assert.equal(calls("turn").at(-1).question.turn, "done");
  await sleep(700);
  assert.equal(calls("turn").length, missed + 1);
});

test("a server that ends between two turns or in the middle of one costs no letter, no guard and no false end", async (t) => {
  const host = await one(t);
  await host.prompt("ses_a");
  await host.serve();
  await isBack(host);
  host.run("ses_a");
  await lastTurn("working");
  // It ends at work: a moment later a new one is there, says nothing runs, and then takes the turn up again.
  await host.serve();
  host.running.delete("ses_a");
  await sleep(400);
  host.run("ses_a");
  letters({ "w1:p1": ["8"] });
  const [, given] = await host.result("ses_a");
  assert.match(given, /LETTER-8\./);
  assert.deepEqual([...new Set(calls("turn").map((call) => call.question.turn))], ["working"], "no end was told");
  // An end nobody heard of is told all the same, a little later.
  host.running.delete("ses_a");
  await lastTurn("done");
});

test("a terminal no server half hears waits longer each time, and is heard once one is there", async (t) => {
  const host = await OpenCode.start(t);
  host.break = (ctx) => (ctx.rpc = undefined);
  await host.serve();
  host.create("ses_a");
  await host.terminal("w1:p1", "ses_a");
  await shows("w1:p1", "ses_a");
  await sleep(1500);
  assert.ok(host.unheard < 10, `${host.unheard} words in vain`);
  host.break = undefined;
  await host.serve();
  assert.match(await host.prompt("ses_a"), /HIDE-GUIDANCE/);
});

test("a terminal the server half never hears holds up one prompt, and none after it", async (t) => {
  const host = await OpenCode.start(t, 4000);
  host.deaf = true;
  host.create("ses_a");
  await host.terminal("w1:p1", "ses_a");
  await shows("w1:p1", "ses_a");
  letters({ "w1:p1": ["1"] });
  assert.match(await host.prompt("ses_a"), /LETTER-1\./);
  const began = Date.now();
  await host.prompt("ses_a");
  assert.ok(Date.now() - began < 2000, `${Date.now() - began} ms`);
});

test("a part of OpenCode that is gone or fails takes nothing of the turn along", async (t) => {
  const broken = () => {
    throw new Error("gone");
  };
  const host = await OpenCode.start(t);
  policy(true);
  host.break = (ctx) => {
    ctx.rpc = undefined;
    ctx.session.get = broken;
    ctx.session.context = broken;
    ctx.session.synthetic = broken;
  };
  await host.serve();
  host.create("ses_a");
  const view = await host.terminal("w1:p1", "ses_a");
  await shows("w1:p1", "ses_a");
  letters({ "w1:p1": ["1"] });
  assert.equal(await host.prompt("ses_a"), null);
  assert.equal(await host.call("ses_a", "write", { path: ".env" }), "Not run: refused for w1:p1", "the guard holds");
  // Nothing the terminal's own data throws ends its timer, and so the terminal.
  const { status } = view.api.data.session;
  view.api.data.session.status = broken;
  await sleep(300);
  view.api.data.session.status = status;
  host.run("ses_a");
  await lastTurn("working");
  // A letter OpenCode never took in stays Hide's.
  assert.deepEqual(calls("confirm"), []);
});
