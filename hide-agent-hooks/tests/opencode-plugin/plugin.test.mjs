// Hide's plugin for OpenCode 2 on a stand-in for its shared server and terminals (`host.mjs`): each conversation gets
// what is its own pane's, whichever pane started the server.

import assert from "node:assert/strict";
import { test } from "node:test";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";
import { HOME, KIT, OpenCode, PROJECT, answers, calls, letters, policy, shows, sleep, until } from "./host.mjs";

const turns = (pane) => calls("turn").filter((call) => call.pane === pane).map((call) => call.question.turn);
const lastTurn = (pane, turn) => until(`${pane} ${turn}`, () => turns(pane).at(-1) === turn);

/** Two panes, each with a conversation of its own. */
async function two(t, budgets) {
  const host = await OpenCode.start(t, budgets);
  host.create("ses_a");
  host.create("ses_b");
  const a = await host.terminal("w1:p1", "ses_a");
  const b = await host.terminal("w1:p2", "ses_b");
  await shows("w1:p1", "ses_a");
  await shows("w1:p2", "ses_b");
  return { host, a, b };
}

test("each pane's conversation gets its own guidance and letters, and a letter is confirmed once it is stored", async (t) => {
  const { host } = await two(t);
  letters({ "w1:p1": ["1"], "w1:p2": ["2"] });
  const given = await host.prompt("ses_b");
  assert.match(given, /^<system-reminder>\nHIDE-GUIDANCE\n\n<hide-memory-receipt [^\n]*LETTER-2\.\n<\/system-reminder>$/);
  const [asked] = calls("prompt");
  assert.deepEqual(asked.hide, { HIDE_SESSION: "ses_b", HIDE_INSTALL: "app" }, "asked for the conversation, and as no pane");
  assert.deepEqual([asked.question.prompt, asked.question.cwd, asked.question.first], ["fix the bug", PROJECT, true]);
  const [confirmed] = await until("the receipt", () => calls("confirm").length && calls("confirm"));
  assert.deepEqual([confirmed.pane, confirmed.question.letters], ["w1:p2", ["2"]]);
  assert.match(await host.prompt("ses_a"), /HIDE-GUIDANCE[^]*LETTER-1\./);
  // Neither is given twice.
  assert.equal(await host.prompt("ses_b", "and the test"), null);
  assert.equal(calls("prompt").at(-1).question.first, false);
});

test("a second pane's first prompt waits for its pane's word, however late Hide takes it", async (t) => {
  const { host } = await two(t);
  answers({ session: { late: 0.7 }, start: { hold: 2 } });
  letters({ "w1:p3": ["3"] });
  // As `opencode --prompt=...` does: the terminal comes to its new conversation and sends the prompt at once.
  const view = await host.terminal("w1:p3");
  view.sessionID = "ses_new";
  host.create("ses_new");
  assert.match(await host.prompt("ses_new"), /HIDE-GUIDANCE[^]*LETTER-3\./);
  assert.equal(calls("prompt").at(-1).question.first, true, "what Hide gives a first prompt goes by this word");
});

test("a first prompt waits for the guidance of a terminal that Hide heard before the server half did", async (t) => {
  const { host } = await two(t);
  // A server that has just started loads its half a moment after a terminal opened.
  host.deaf = true;
  const view = await host.terminal("w1:p3");
  view.sessionID = "ses_new";
  host.create("ses_new");
  await shows("w1:p3", "ses_new");
  setTimeout(() => (host.deaf = false), 400);
  assert.match(await host.prompt("ses_new"), /HIDE-GUIDANCE/);
});

test("a first prompt has its pane's guidance when Hide takes too long, and its letter with the first tool's result", async (t) => {
  const { host } = await two(t, 5000);
  answers({ session: { hold: 30 }, prompt: { hold: 30 } });
  letters({ "w1:p3": ["3"] });
  const view = await host.terminal("w1:p3");
  await until("the guidance read", () => calls("start").some((call) => call.pane === "w1:p3"));
  view.sessionID = "ses_new";
  host.create("ses_new");
  assert.equal(await host.prompt("ses_new"), "<system-reminder>\nHIDE-GUIDANCE\n</system-reminder>");
  answers({});
  await until("the word Hide took", () => calls("session").at(-1).question.session_id === "ses_new" && calls("subagents").at(-1).pane === "w1:p3");
  assert.match((await host.result("ses_new"))[1], /LETTER-3\./);
  await until("the receipt", () => calls("confirm").some((call) => call.question.letters.includes("3")));
  const next = await host.prompt("ses_new", "and the test");
  assert.match(next, /^<system-reminder>\n<hide-memory-receipt [^\n]*\n<\/system-reminder>$/, "the Memory index is still due");
  assert.doesNotMatch(next, /GUIDANCE|LETTER/, "and neither of the others comes twice");
});

test("what a pane said of a conversation it only passed over ends with it", async (t) => {
  const { host } = await two(t);
  const own = (words) => ({ start: { say: JSON.stringify({ pane: "w1:p3", context: words }) } });
  // It opens in another checkout, and Hide has not answered to its word before it is on its way again.
  answers({ ...own("OF-ANOTHER-CHECKOUT"), session: { hold: 1 } });
  for (const session of ["ses_x", "ses_y"]) host.create(session);
  const passing = await host.terminal("w1:p3");
  await until("its guidance read", () => calls("start").some((call) => call.pane === "w1:p3"));
  passing.sessionID = "ses_a";
  await until("its word of a's", () => calls("session").at(-1).question.session_id === "ses_a" && calls("session").at(-1).pane === "w1:p3");
  passing.sessionID = "ses_x";
  await until("its word of x", () => calls("session").at(-1).question.session_id === "ses_x");
  passing.sessionID = "ses_y";
  await until("its word of y", () => calls("session").at(-1).question.session_id === "ses_y");
  answers({});
  const began = Date.now();
  assert.equal(await host.prompt("ses_x"), null, "a prompt from no pane");
  assert.match(await host.prompt("ses_a"), /^<system-reminder>\nHIDE-GUIDANCE\n/, "the pane that shows it speaks for it");
  assert.match(await host.prompt("ses_y"), /^<system-reminder>\nOF-ANOTHER-CHECKOUT\n/, "and the other one where it is");
  assert.ok(Date.now() - began < 10000, "and none waits for a pane that went");
});

test("of two panes that show one conversation the guidance is the one's that speaks, whoever said it last", async (t) => {
  const host = await OpenCode.start(t);
  host.create("ses_a");
  answers({ start: { say: JSON.stringify({ pane: "w1:p3", context: "OF-ANOTHER-CHECKOUT" }) } });
  const last = await host.terminal("w1:p3");
  await until("its guidance read", () => calls("start").length === 1);
  answers({});
  await host.terminal("w1:p1", "ses_a");
  await shows("w1:p1", "ses_a");
  last.sessionID = "ses_a";
  await shows("w1:p3", "ses_a");
  // To the server that starts again each says it anew, in no order of theirs.
  await host.serve();
  assert.match(await host.prompt("ses_a"), /^<system-reminder>\nOF-ANOTHER-CHECKOUT\n/);
});

test("a terminal that ended on its way, without a word, gives its guidance to one prompt at most", async (t) => {
  const host = await OpenCode.start(t, 3000);
  host.create("ses_a");
  const { shows: say } = host.instances.get(PROJECT).handlers;
  say({ at: "w1:p9", session: "ses_a", guidance: "OF-A-DEAD-ONE" });
  assert.match(await host.prompt("ses_a"), /OF-A-DEAD-ONE/, "Hide may yet take its word");
  host.messages.set("ses_a", []);
  host.publish("session.compaction.ended", { sessionID: "ses_a" });
  await host.heard();
  assert.equal(await host.prompt("ses_a", "from no pane"), null);
  // One whose word Hide had taken is nobody's either, once Hide names no pane.
  say({ at: "w1:p9", session: "ses_a", pane: "w1:p9", guidance: "OF-A-DEAD-ONE" });
  assert.equal(await host.prompt("ses_a", "and again"), null);
});

test("a conversation keeps the sixteen terminals that came last", async (t) => {
  const { host } = await two(t);
  const { shows: say } = host.instances.get(PROJECT).handlers;
  const panes = Array.from({ length: 20 }, (_, i) => `w2:p${i}`);
  for (const at of panes) say({ at, session: "ses_a", pane: at, guidance: `GUIDANCE-OF-${at}.` });
  // Hide does not answer, so the terminals alone say whose the guidance is.
  answers({ prompt: { exit: 3 } });
  assert.match(await host.prompt("ses_a"), /GUIDANCE-OF-w2:p19\./);
  for (const at of panes.slice(4)) say({ at, session: "ses_a", left: true });
  assert.equal(await host.prompt("ses_a", "and the test"), null, "the first four, and the pane before them, were forgotten");
});

test("a pane whose guidance could not be read holds up no prompt", async (t) => {
  const host = await OpenCode.start(t);
  answers({ start: { exit: 3 } });
  host.create("ses_a");
  await host.terminal("w1:p1", "ses_a");
  await shows("w1:p1", "ses_a");
  letters({ "w1:p1": ["1"] });
  const began = Date.now();
  assert.match(await host.prompt("ses_a"), /LETTER-1\./);
  assert.ok(Date.now() - began < 10000);
});

test("a conversation that moved to another folder has its pane there too, and waits for nothing", async (t) => {
  const { host } = await two(t);
  await host.prompt("ses_a");
  host.sessions.get("ses_a").location = { directory: HOME };
  letters({ "w1:p1": ["1"] });
  const began = Date.now();
  const given = await host.prompt("ses_a", "and there");
  assert.match(given, /LETTER-1\./);
  assert.doesNotMatch(given, /GUIDANCE/, "it holds it already");
  assert.ok(Date.now() - began < 10000, "its half there heard of the pane");
});

test("two prompts at once have the guidance once", async (t) => {
  const { host } = await two(t);
  const prompt = (text) => host.instances.get(PROJECT).hooks["session.prompt"]({ sessionID: "ses_a", prompt: { text, files: [] }, delivery: "steer" });
  await Promise.all([prompt("fix the bug"), prompt("and the test")]);
  const texts = host.messages.get("ses_a").map((message) => message.text);
  assert.deepEqual([texts.length, texts.filter((text) => text.includes("HIDE-GUIDANCE")).length], [1, 1]);
});

test("a server half with every place taken keeps the letter on its way and serves the newest conversation", async (t) => {
  const { host } = await two(t);
  letters({ "w1:p1": ["1"] });
  const hook = host.instances.get(PROJECT).hooks["session.prompt"];
  await hook({ sessionID: "ses_a", prompt: { text: "fix the bug", files: [] }, delivery: "queue" });
  const [waiting] = host.messages.get("ses_a");
  // Past the 256 it keeps.
  for (let i = 0; i < 300; i += 1) await host.call(`ses_${i}`, "question", {});
  host.publish("session.inbox.delivered", { sessionID: "ses_a", inboxID: waiting.id });
  const [confirmed] = await until("its receipt", () => calls("confirm").length && calls("confirm"));
  assert.deepEqual(confirmed.question.letters, ["1"]);
  policy(true);
  assert.equal(await host.call("ses_299", "write", { path: ".env" }), "Not run: refused for None");
});

test("past sixteen questions at once a call runs unasked, and Hide hears that one was lost", async (t) => {
  const { host } = await two(t);
  await host.prompt("ses_a");
  policy(true);
  answers({ tool: { hold: 2 } });
  const asked = calls("tool").length;
  const held = Array.from({ length: 16 }, (_, i) => host.call("ses_a", "write", { path: ".env" }, `call_${i}`));
  await until("sixteen at work", () => calls("tool").length === asked + 16);
  assert.equal(await host.call("ses_a", "write", { path: ".env" }, "call_16"), null);
  assert.deepEqual(new Set(await Promise.all(held)), new Set(["Not run: refused for w1:p1"]));
  answers({});
  assert.equal(await host.call("ses_a", "write", { path: ".env" }, "call_17"), "Not run: refused for w1:p1");
  assert.equal(calls("tool").at(-1).question.lost, 1);
});

test("a letter that comes while the conversation works stands after a tool's result", async (t) => {
  const { host } = await two(t);
  await host.prompt("ses_a");
  letters({ "w1:p1": ["1"], "w1:p2": ["2"] });
  // A script's inner call, a failed one and a subagent's carry none.
  host.create("ses_child", "ses_a");
  assert.deepEqual(await host.result("ses_a", "call_1", { codemode: true }), ["RESULT"]);
  assert.deepEqual(await host.result("ses_a", "call_2", { status: "error" }), ["RESULT"]);
  assert.deepEqual(await host.result("ses_child", "call_3"), ["RESULT"]);
  // Another plugin took Hide's text out: the letter never reached the model and comes again.
  const [, lost] = await host.result("ses_a", "call_4", { stored: (content) => content.slice(0, 1) });
  assert.match(lost, /^<system-reminder>\nLETTER-1\.\n<\/system-reminder>$/);
  await host.heard();
  assert.deepEqual(calls("confirm"), []);
  const [result, given] = await host.result("ses_a", "call_5");
  assert.equal(result, "RESULT");
  assert.match(given, /LETTER-1\./);
  const [confirmed] = await until("the receipt", () => calls("confirm").length && calls("confirm"));
  assert.deepEqual([confirmed.pane, confirmed.question.letters], ["w1:p1", ["1"]]);
});

test("a refusal reaches the model in the guard's words, by whichever way the tool is called", async (t) => {
  const { host } = await two(t);
  await host.prompt("ses_a");
  const opens = { command: "open report.html" };
  assert.equal(await host.call("ses_b", "shell", opens), "Not run: refused for w1:p2");
  // From inside a script, and of a subagent, whose calls are its conversation's.
  assert.equal(await host.call("ses_a", "shell", opens, "call_2", true), "Not run: refused for w1:p1");
  host.create("ses_child", "ses_a");
  assert.equal(await host.call("ses_child", "shell", opens, "call_3"), "Not run: refused for w1:p1");
  assert.equal(calls("tool").at(-1).question.session_id, "ses_a");
  // A command's own folder is below the conversation's, never the server's.
  await host.call("ses_a", "shell", { ...opens, workdir: "sub" }, "call_4");
  assert.equal(calls("tool").at(-1).question.cwd, path.join(PROJECT, "sub"));

  // With no protection on and no plan, nearly every call starts no program.
  const asked = calls("tool").length;
  for (const [tool, input] of [["shell", { command: "ls" }], ["write", { path: ".env" }], ["read", { path: ".env" }], ["question", {}], ["execute", { code: "x" }]]) {
    assert.equal(await host.call("ses_a", tool, input), null, tool);
  }
  assert.equal(calls("tool").length, asked);
  policy(true);
  const patchText = "*** Begin Patch\n*** Update File: .env\n+KEY=1\n*** End Patch";
  for (const [tool, input, args] of [
    ["write", { path: ".env", content: "KEY=1" }, { path: ".env" }],
    ["edit", { path: ".env", oldString: "a" }, { path: ".env" }],
    ["read", { path: ".env" }, { path: ".env" }],
    ["patch", { patchText }, { patchText: "*** Begin Patch\n*** Update File: .env\n*** End Patch" }],
    ["opencode_worktree_remove", { directory: "/w/other", force: true }, { directory: "/w/other" }],
  ]) {
    assert.equal(await host.call("ses_a", tool, input), "Not run: refused for w1:p1", tool);
    assert.deepEqual(calls("tool").at(-1).question.args, args, "and a write's content stays here");
  }
  policy(false);
  // A plan put up in the middle of a turn counts from the next call.
  writeFileSync(path.join(KIT, "plan.json"), JSON.stringify({ bounds: { write: true, shell: false } }));
  assert.equal(await host.call("ses_a", "write", { path: ".env" }), "Not run: refused for w1:p1");
});

test("a tab changes whose conversation a pane has, and the pane that came to one last speaks for it", async (t) => {
  const { host, a, b } = await two(t);
  await host.prompt("ses_b");
  a.sessionID = "ses_b";
  await shows("w1:p1", "ses_b");
  letters({ "w1:p1": ["1"], "w1:p2": ["2"] });
  assert.match(await host.prompt("ses_b"), /LETTER-1\./);
  // Both show it work, each in its own pane.
  host.run("ses_b");
  await lastTurn("w1:p1", "working");
  await lastTurn("w1:p2", "working");
  // The first one's own conversation is shown by nobody now: it gets nothing, and no pane is asked for it.
  assert.equal(await host.prompt("ses_a"), null);
  assert.equal(calls("prompt").at(-1).pane, null);
  assert.equal(await host.call("ses_a", "shell", { command: "open report.html" }), null, "the opener is a pane's");
  assert.deepEqual(await host.result("ses_a"), ["RESULT"]);
  // Back in its own, it is its pane's again.
  a.sessionID = "ses_a";
  await until("the way back", () => calls("session").filter((call) => call.question.session_id === "ses_a").length === 2);
  letters({ "w1:p1": ["3"], "w1:p2": ["4"] });
  assert.match(await host.prompt("ses_a"), /LETTER-3\./);
  assert.match(await host.prompt("ses_b"), /LETTER-4\./);
  // The start screen shows none: the pane stays with the conversation it showed last.
  b.sessionID = undefined;
  await sleep(300);
  letters({ "w1:p2": ["5"] });
  assert.match(await host.prompt("ses_b"), /LETTER-5\./);
});

test("a conversation's command runs as the pane that shows it, and never as the one that started the server", async (t) => {
  const { host, a } = await two(t);
  const own = { HIDE_PANE_ID: "w1:p2", HIDE_CAP_REF: "/capabilities/second" };
  const as = (pane, session) => ({ HIDE_PANE_ID: pane, HIDE_SESSION: session, HIDE_STATE_DIR: "/captured-state", HIDE_INSTALL: "app" });
  await host.prompt("ses_a");
  await host.prompt("ses_b");
  await host.call("ses_b", "shell", { command: "hide inbox" }, "call_1");
  assert.deepEqual(host.command("hide inbox", own), as("w1:p2", "ses_b"));
  // A subagent's, whose own conversation no terminal gave variables.
  host.create("ses_child", "ses_a");
  await host.call("ses_child", "shell", { command: "hide inbox" }, "call_2");
  assert.deepEqual(host.command("hide inbox", {}), as("w1:p1", "ses_a"));
  // The same command of both at once: told apart by the terminal, and where nothing tells, nobody's.
  await host.call("ses_a", "shell", { command: "hide inbox" }, "call_3");
  await host.call("ses_b", "shell", { command: "hide inbox" }, "call_4");
  assert.deepEqual(host.command("hide inbox", own), as("w1:p2", "ses_b"));
  assert.deepEqual(host.command("hide inbox", {}), as("w1:p1", "ses_a"));
  await host.call("ses_a", "shell", { command: "hide inbox" }, "call_5");
  await host.call("ses_b", "shell", { command: "hide inbox" }, "call_6");
  assert.deepEqual(host.command("hide inbox", {}), {});
  host.rest("ses_a");
  host.rest("ses_b");
  await host.heard();
  // One the person typed keeps the terminal's, and one of a pane that went elsewhere loses them.
  assert.deepEqual(host.command("hide inbox", own), own);
  // What its start chose is no command's to see, a person's own one included.
  assert.deepEqual(host.command("env", { ...own, [MODEL]: "acme/m-1", [EFFORT]: "high", [FORK]: "ses_a" }), own);
  a.sessionID = "ses_b";
  await shows("w1:p1", "ses_b");
  await host.prompt("ses_a");
  await host.call("ses_a", "shell", { command: "hide inbox" }, "call_7");
  assert.deepEqual(host.command("hide inbox", { HIDE_PANE_ID: "w1:p1", HIDE_CAP_REF: "/capabilities/first" }), {});
  // A pane of another Hide's on the account is that one's to name.
  const another = { HIDE_PANE_ID: "w9:p9", HIDE_INSTALL: "root:/another" };
  await host.call("ses_b", "shell", { command: "hide inbox" }, "call_8");
  assert.deepEqual(host.command("hide inbox", another), another);
});

const MODEL = "HIDE_OPENCODE_MODEL";
const EFFORT = "HIDE_OPENCODE_EFFORT";
const FORK = "HIDE_OPENCODE_FORK";
const PROMPT_FILE = "HIDE_OPENCODE_PROMPT_FILE";

/** The variable of a start whose first prompt is `text`, in a file as Hide keeps it. */
function prompted(text) {
  const file = path.join(KIT, "first-prompt");
  writeFileSync(file, `--prompt=${text}`);
  return { [PROMPT_FILE]: file };
}

test("a start with a model opens a conversation that has it before OpenCode sends anything", async (t) => {
  const { host } = await two(t);
  letters({ "w1:p3": ["3"], "w1:p4": ["4"] });
  host.defaultModel = undefined;
  const starts = [
    [{ [MODEL]: "router/vendor/m-1", [EFFORT]: "high" }, `/new -x "한글"\n'둘째' 줄 $HOME\n`.repeat(500), { providerID: "router", id: "vendor/m-1", variant: "high" }],
    [{ [MODEL]: "acme/m-2" }, "", { providerID: "acme", id: "m-2" }],
    [{ [EFFORT]: "low" }, "fix it", { providerID: "acme", id: "usual", variant: "low" }],
  ];
  for (const [index, [env, text, model]] of starts.entries()) {
    const pane = `w1:p${index + 3}`;
    const view = await host.terminal(pane, undefined, { ...env, ...(text ? prompted(text) : {}) });
    // A server that has just started learns its default model a moment later.
    if (!env[MODEL]) setTimeout(() => (host.defaultModel = { providerID: "acme", id: "usual" }), 200);
    await view.opened;
    assert.deepEqual(host.sessions.get(view.sessionID).model, model, "the pane shows it from the start");
    assert.ok(!view.left.some((name) => name.startsWith("HIDE_OPENCODE_")), "and no program after this one sees it");
    assert.ok(!existsSync(path.join(KIT, "first-prompt")), "its file goes once it is read");
    if (text) {
      const sent = await until("the prompt", () => host.asked.find((each) => each.sessionID === view.sessionID));
      assert.deepEqual([sent.text, sent.model], [text, model]);
      assert.match(sent.given, /HIDE-GUIDANCE/);
    }
    await shows(pane, view.sessionID);
  }
  assert.match(host.asked[0].given, /LETTER-3\./, "the conversation is its pane's before its first prompt");
  assert.equal(host.asked.length, 2, "one with no prompt sends none");
});

test("no first prompt goes before OpenCode read its settings, which name the model it goes to", async (t) => {
  const { host } = await two(t);
  host.settings = false;
  host.defaultModel = { providerID: "other", id: "by-its-key" };
  const plain = await host.terminal("w1:p3", undefined, {}, ["--prompt=fix it"]);
  const effort = await host.terminal("w1:p4", undefined, { [EFFORT]: "low", ...prompted("fix it") });
  let opened = 0;
  for (const view of [plain, effort]) view.opened.then(() => (opened += 1));
  await sleep(300);
  assert.deepEqual([opened, host.asked], [0, []], "OpenCode sends nothing while it waits for a plugin");
  host.defaultModel = { providerID: "acme", id: "usual" };
  host.settings = true;
  await Promise.all([plain.opened, effort.opened]);
  assert.deepEqual(host.sessions.get(effort.sessionID).model, { providerID: "acme", id: "usual", variant: "low" });
  // One with no prompt has nothing to hold back.
  host.settings = false;
  const bare = await host.terminal("w1:p5");
  assert.equal(typeof bare.cleanup, "function");
});

test("a start whose conversation cannot be made ends in words and sends nothing", async (t) => {
  const { host } = await two(t);
  const words = [];
  t.mock.method(process.stderr, "write", (text) => words.push(text));
  t.mock.method(process, "exit", (code) => words.push(code));
  const bare = await host.terminal("w1:p3", undefined, { [MODEL]: "gpt-9", ...prompted("fix it") });
  await bare.opened;
  host.refuses = "the server is ending";
  const refused = await host.terminal("w1:p4", undefined, { [MODEL]: "acme/m-1", [EFFORT]: "high", ...prompted("fix it") });
  await refused.opened;
  await (await host.terminal("w1:p6", undefined, { [MODEL]: "acme/m-1", [PROMPT_FILE]: path.join(KIT, "gone") })).opened;
  await (await host.terminal("w1:p5", undefined, { [FORK]: "ses_a" })).opened;
  t.mock.restoreAll();
  assert.match(words.splice(4, 2)[0], /^hide: OpenCode could not start with the model acme\/m-1: ENOENT.* Nothing was sent\.\n$/);
  assert.deepEqual(words, [
    "hide: OpenCode could not start with the model gpt-9: OpenCode names a model with its provider first, as provider/model. Nothing was sent.\n",
    1,
    "hide: OpenCode could not start with the model acme/m-1 and the effort high: the server is ending. Nothing was sent.\n",
    1,
    "hide: OpenCode could not start with a copy of the conversation to fork: the server is ending. Nothing was sent.\n",
    1,
  ]);
  assert.deepEqual([host.asked, bare.destroyed, refused.destroyed, refused.sessionID], [[], true, true, undefined]);
});

test("a start that forks a conversation opens on a copy of it, the pane's from its first word", async (t) => {
  const { host } = await two(t);
  const asked = calls("session").length;
  const view = await host.terminal("w1:p3", undefined, { [FORK]: "ses_a" });
  await view.opened;
  assert.deepEqual([view.sessionID, host.sessions.get("ses_forked").fork], ["ses_forked", { sessionID: "ses_a" }]);
  assert.ok(!view.left.includes(FORK), "and no program after this one sees it");
  await shows("w1:p3", "ses_forked");
  const told = calls("session").slice(asked).filter(({ pane }) => pane === "w1:p3").map(({ question }) => question.session_id);
  assert.deepEqual([...new Set(told)], ["ses_forked"], "it never says that it shows the source");
  assert.deepEqual(host.asked, [], "a fork sends nothing");
});

test("the pane's turn follows its conversation, the person's answers and what covers the prompt", async (t) => {
  const { host, a } = await two(t);
  assert.equal(calls("session")[0].question.tells_cover, true);
  host.run("ses_a");
  await lastTurn("w1:p1", "working");
  // A question and a permission, a subagent's too.
  host.create("ses_child", "ses_a");
  for (const asked of ["form ses_a", "permission ses_child"]) {
    host.asking.set(asked, [{}]);
    await lastTurn("w1:p1", "waiting");
    host.asking.delete(asked);
    await lastTurn("w1:p1", "working");
  }
  host.rest("ses_a");
  await lastTurn("w1:p1", "done");
  const rests = { mode: "base", pending: [], focused: { plainText: "" } };
  for (const [what, view] of Object.entries({
    "a list in a mode of its own": { mode: "modal", focused: { plainText: "" } },
    "a list being searched": { mode: "modal", focused: { plainText: "gpt" } },
    "the terminal pane": { focused: {} },
    "the diff panel": { focused: null },
    "a key that waits for its second": { pending: [{ key: "ctrl+x" }] },
    "a draft of blanks": { focused: { plainText: " \n" } },
  })) {
    const before = turns("w1:p1").length;
    Object.assign(a, view);
    await lastTurn("w1:p1", "waiting");
    Object.assign(a, rests);
    await lastTurn("w1:p1", "done");
    assert.equal(turns("w1:p1").length, before + 2, what);
  }
  // A draft is on the screen for the letter's bell to read, a command being completed too.
  const before = turns("w1:p1").length;
  Object.assign(a, { mode: "autocomplete", focused: { plainText: "/mo" } });
  await sleep(300);
  Object.assign(a, { mode: "base", focused: { plainText: "a draft" } });
  await sleep(300);
  Object.assign(a, rests);
  assert.equal(turns("w1:p1").length, before);
  // A turn the person stopped rests without being announced as finished.
  host.run("ses_a");
  await lastTurn("w1:p1", "working");
  host.rest("ses_a", "interrupted");
  await lastTurn("w1:p1", "idle");
  // A turn that is over before the terminal looked again ended all the same, and says why it failed in OpenCode
  // 2.6.7's words for a used-up account (2026-12-30).
  host.run("ses_a");
  host.rest("ses_a", "failed", { type: "provider.quota", message: "The usage limit has been reached", status: 429 });
  await lastTurn("w1:p1", "done");
  const failed = () => calls("turn").at(-1).question.failed;
  assert.deepEqual(failed(), { kind: "provider.quota", message: "The usage limit has been reached" });
  host.run("ses_a");
  await lastTurn("w1:p1", "working");
  host.rest("ses_a");
  await lastTurn("w1:p1", "done");
  assert.equal(failed(), undefined);
  assert.ok(calls("turn").every((call) => call.pane === "w1:p1"), "the other pane rested all along");
});

test("a terminal that cannot tell what covers its prompt claims nothing", async (t) => {
  const host = await OpenCode.start(t);
  host.create("ses_a");
  const view = await host.terminal("w1:p1");
  delete view.api.keymap;
  view.sessionID = "ses_a";
  await shows("w1:p1", "ses_a");
  assert.equal(calls("session")[0].question.tells_cover, false);
  host.run("ses_a");
  host.rest("ses_a");
  await sleep(300);
  assert.ok(!turns("w1:p1").includes("waiting"));
});

test("the subagents at work are the pane's whose conversation started them", async (t) => {
  const { host } = await two(t);
  const counts = (pane) => calls("subagents").filter((call) => call.pane === pane).map(({ question: { working, done, running } }) => ({ working, done, running }));
  host.create("ses_one", "ses_a", { title: "count the words", agent: "explore", time: { created: 5 } });
  host.create("ses_two", "ses_one", { title: "read a file", agent: "general", time: { created: 6 } });
  host.run("ses_one");
  host.run("ses_two");
  const [first, second] = [
    { id: "ses_one", kind: "explore", task: "count the words", started_unix_ms: 5 },
    { id: "ses_two", kind: "general", task: "read a file", started_unix_ms: 6 },
  ];
  await until("both", () => counts("w1:p1").at(-1).working === 2);
  assert.deepEqual(counts("w1:p1").at(-1).running, [first, second]);
  host.rest("ses_one");
  await until("one", () => counts("w1:p1").at(-1).done === 1);
  assert.deepEqual(counts("w1:p1").at(-1), { working: 1, done: 1, running: [second] });
  host.rest("ses_two");
  await until("none", () => counts("w1:p1").at(-1).done === 2);
  assert.deepEqual(counts("w1:p2"), [{ working: 0, done: 0, running: [] }]);
});

test("the guidance comes again once a compaction took it, and not after a server that started again or a fork", async (t) => {
  const { host, a } = await two(t);
  await host.prompt("ses_a");
  await host.serve();
  assert.equal(await host.prompt("ses_a"), null, "the conversation holds it");
  host.messages.set("ses_fork", host.messages.get("ses_a"));
  host.create("ses_fork");
  a.sessionID = "ses_fork";
  await shows("w1:p1", "ses_fork");
  assert.equal(await host.prompt("ses_fork"), null);
  host.messages.set("ses_fork", []);
  host.publish("session.compaction.ended", { sessionID: "ses_fork" });
  await host.heard();
  assert.match(await host.prompt("ses_fork"), /HIDE-GUIDANCE\n\n<hide-memory-receipt/);
});

test("outside every pane nothing waits, nothing is told and the project's protections hold", async (t) => {
  const host = await OpenCode.start(t);
  host.create("ses_a");
  // A plain terminal, one of another Hide's panes and one a conversation's own command opened.
  await host.terminal(undefined, "ses_a");
  await host.terminal("w9:p9", "ses_a", { HIDE_INSTALL: "root:/another" });
  await host.terminal("w1:p1", "ses_a", { HIDE_SESSION: "ses_b" });
  const began = Date.now();
  assert.equal(await host.prompt("ses_a"), null);
  assert.deepEqual(await host.result("ses_a"), ["RESULT"]);
  assert.equal(await host.call("ses_a", "shell", { command: "open report.html" }), null);
  assert.deepEqual(calls().map((call) => [call.operation, call.pane]), [["prompt", null]]);
  policy(true);
  assert.equal(await host.call("ses_a", "read", { path: ".env" }), "Not run: refused for None");
  assert.ok(Date.now() - began < 10000);
});
