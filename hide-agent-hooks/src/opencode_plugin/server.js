// Hide's plugin for OpenCode 2, its server half, written by Hide's install kit (hide-agent-hooks).
// An edit is kept and shown as edited in Settings; Reinstall puts Hide's back.
//
// OpenCode 2 runs every conversation of an account in one background server, whichever terminal shows it, and this half
// runs there once for each project folder. The server has the variables of the pane that started it first, which say
// nothing of a conversation: each question names its conversation (`HIDE_SESSION`), and Hide finds the pane that shows
// it. A pane shows the one its own terminal told Hide of, which is the other half's to do (`tui.js`, beside this one).
// A conversation no pane of Hide's shows gets nothing but the project's guardrails.
//
// OpenCode takes a throw in a prompt's hook for a prompt to give back unsent and one around a tool for the tool's
// result, and waits for a hook as long as it takes. So nothing here throws but a refusal, and each question has a limit
// of its own, after which the turn goes on as if Hide were not there.

import { spawn } from "node:child_process";
import { readFileSync, readlinkSync, statSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";

const HELPER = __HIDE_HELPER__;
const ROUTE = __HIDE_ROUTE__;
const VERSION = __HIDE_VERSION__;
// This installation's own name, so that two Hides on one account keep their halves apart.
export const NAME = "__HIDE_NAME__";

export const BUDGETS = __HIDE_BUDGETS__;
// How long a report no helper answered waits before it is told again, each time; past the last it is given up.
const REPORT_WAITS_MS = [500, 2000, 5000, 10000];
// While Hide does not take what a pane shows, as when it is not running, the wait doubles up to this.
const SAY_AGAIN_MS = 15000;
// How long the first prompt of a conversation waits for a terminal of a pane to say that it shows it: OpenCode's
// terminal comes to a new conversation before it sends the prompt, and its word travels beside it.
const CLAIM_WAIT_MS = 300;
// What the wait for Hide to take that word leaves of a prompt's budget for the prompt's own question.
const PROMPT_SHARE_MS = 900;
const LOOKUP_BUDGET_MS = 300;
const CONVERSATION_LIMIT = 256;
const HANDOVER_LIMIT = 16;
const HANDOVER_AGE_MS = 10 * 60 * 1000;
const CONFIRMED_LIMIT = 512;
const TERMINAL_LIMIT = 16;
const CALL_LIMIT = 256;
// How a Memory index a session started with is marked (`hide-session/src/label_transcript.rs`).
const MEMORY_START = '<hide-memory-receipt event="SessionStart"';
// What a pane's own shell gives a `hide` command to say whose it is, and with it which `hide` that is.
const PANE_NAMES = __HIDE_PANE_NAMES__;
const PROGRAM_NAME = "HIDE_INSTALL_CLI";

__HIDE_HELPER_CALL__

export { helperPresent, withBudget };

__HIDE_GUARD_LOOK__

/** What this file's route says of the Hide that wrote it: its state folder, and the installation it is. */
const routed = (argument) => (ROUTE.includes(argument) ? Buffer.from(ROUTE[ROUTE.indexOf(argument) + 1], "base64url").toString() : undefined);
const STATE_DIR = routed("--state-dir-b64");
export const INSTALL = routed("--install-b64");

// What a terminal says to this half, on OpenCode's own plugin calls: that a pane has one (`shows` with no session), that
// its pane (`at`) comes to a conversation, with the guidance it read when it opened, the name Hide knows the pane by once
// it took that (`pane`), and that the pane left (`left`).
const OBJECT = { type: "object" };
export const RPC = { id: NAME, methods: { shows: { input: OBJECT, output: OBJECT } }, events: {} };

// Whether any terminal of a pane has spoken to this server, kept for the process: OpenCode loads this file anew for each
// folder. A server no pane's terminal ever spoke to waits for none.
const IN_PANES = Symbol.for(`${NAME}.panes`);

const strings = (value) => (Array.isArray(value) ? value.filter((each) => typeof each === "string") : []);

/** Keeps `key` as the newest entry of `map`, the oldest going first past `limit`, one `keep` spares after the others. */
export function remember(map, key, value, limit, keep = () => false) {
  map.delete(key);
  map.set(key, value);
  if (map.size <= limit) return;
  const others = [...map.keys()].filter((each) => each !== key);
  map.delete(others.find((each) => !keep(map.get(each))) ?? others[0]);
}

/** Asks Hide's helper for one half. */
export class Asker {
  constructor(env) {
    this.env = env;
    this.running = new Set();
    this.lost = 0;
    this.closed = false;
  }

  /**
   * The helper's answer, or null. `as` is what the question says of who asks beside this process's own variables: the
   * conversation it speaks for (`HIDE_SESSION`), from the server for itself and from a pane for what the pane shows.
   */
  async ask(operation, input, budgetMs, as) {
    if (this.closed || budgetMs <= 0) return null;
    return askHelper(this, "opencode", operation, { ...input, native_session: input.session_id }, budgetMs, { ...this.env, ...as });
  }

  /** Ends every helper still at work; nothing starts after. */
  close() {
    this.closed = true;
    for (const child of this.running) {
      try {
        child.kill("SIGKILL");
      } catch {}
    }
  }
}

/**
 * Tells Hide what moved, off every turn's time: one report runs at a time and only the newest of a kind follows it. One
 * no helper answered is told again, since nothing after a turn's end would say it; what a pane shows is told until Hide
 * took it, and holds back the rest, which would be said of the conversation before.
 */
export class Reports {
  constructor(asker) {
    this.asker = asker;
    this.waiting = new Map();
    this.sending = false;
    this.wake = () => {};
  }

  /**
   * `how` goes with the question: `as` whom it is asked ({@link Asker.ask}), `until` for one that is told again for as long as
   * its answer does not say it was taken, and `then` for the answer, null once it was given up.
   */
  tell(operation, input, how = {}) {
    this.waiting.set(operation, { input, how });
    // Something newer does not sit out the wait of what failed before it.
    this.wake();
    if (!this.sending) void this.send();
  }

  async send() {
    this.sending = true;
    let failed = 0;
    while (this.waiting.size > 0 && !this.asker.closed) {
      const [operation, report] = this.waiting.entries().next().value;
      this.waiting.delete(operation);
      const { input, how } = report;
      const answer = await this.asker.ask(operation, input, BUDGETS.report, how.as);
      const taken = how.until ? how.until(answer) : answer !== null;
      const wait = how.until ? Math.min(REPORT_WAITS_MS[0] * 2 ** failed, SAY_AGAIN_MS) : REPORT_WAITS_MS[failed];
      if (taken || wait === undefined) {
        failed = 0;
        try {
          how.then?.(answer);
        } catch {}
        continue;
      }
      failed += 1;
      // What was told meanwhile is newer; the order stays as it was.
      if (!this.waiting.has(operation)) this.waiting = new Map([[operation, report], ...this.waiting]);
      await withBudget(new Promise((resolve) => (this.wake = resolve)), wait);
    }
    // In the same step as the last look at what waits, so nothing told after it is left lying.
    this.sending = false;
  }
}

/** One person's conversation, as the server half knows it. */
function conversation(state, key) {
  let found = state.conversations.get(key);
  found ??= {
    key,
    // Hide answered that no pane shows it: only its prompts and the guards every session has ask again.
    outside: false,
    pane: null,
    // Whom a question for it is asked as; the installation is said once a pane of it came to the conversation.
    as: { HIDE_SESSION: key },
    // The terminals that show it, the one that came last at the end, each with its pane's guidance: `pane` is null until
    // Hide took its word. What a terminal said ends as it leaves.
    terminals: new Map(),
    // One of them came (`claimed`), Hide took the word of the last that did (`told`), and one has its guidance (`briefed`).
    claimed: signal(),
    told: signal(),
    briefed: signal(),
    // The guidance its messages hold, and whether they hold the Memory index: unknown (null) until read, and again once
    // something took messages out.
    guided: new Set(),
    memoryStarted: null,
    // The prompt before this one, done with.
    prompted: Promise.resolve(),
    plan: null,
    planSeen: {},
    asking: false,
    // Letters given and not yet stored, by the message or the tool call that carries them, and those on their way back.
    handovers: new Map(),
    confirming: new Set(),
    confirmed: new Map(),
  };
  remember(state.conversations, key, found, CONVERSATION_LIMIT, (each) => each.handovers.size > 0 || each.confirming.size > 0);
  return found;
}

/** Something that comes once: `come` lets every wait for it go on. A wait in vain says it came, so it is waited for once. */
function signal() {
  let come;
  const came = new Promise((resolve) => (come = resolve));
  const within = async (budgetMs) => {
    const inTime = await withBudget(came, budgetMs);
    come(true);
    return inTime === true;
  };
  return { come: () => come(true), within };
}

/** The session above `sessionID` (null for a person's own), from OpenCode's events, else asked; undefined when unknown. */
async function parentOf(state, sessionID) {
  if (state.parents.has(sessionID)) return state.parents.get(sessionID);
  const answer = await withBudget(state.ctx.session.get({ sessionID }), LOOKUP_BUDGET_MS);
  const info = answer?.data ?? answer;
  if (info?.id !== sessionID) return undefined;
  remember(state.parents, sessionID, info.parentID ?? null, CONVERSATION_LIMIT * 4);
  return info.parentID ?? null;
}

/** The conversation of a person `sessionID` works for: itself, or the one its subagent was asked in. */
async function rootOf(state, sessionID) {
  const seen = new Set();
  let current = sessionID;
  while (!seen.has(current)) {
    seen.add(current);
    const parent = await parentOf(state, current);
    if (!parent) break;
    current = parent;
  }
  return current;
}

/** Asks for `of`'s pane; the answer says which pane that is, or that no pane shows it. */
async function ask(state, of, operation, input, budgetMs) {
  const answer = await state.asker.ask(operation, { ...input, session_id: of.key }, budgetMs, of.as);
  if (answer !== null && "pane" in answer) {
    of.pane = typeof answer.pane === "string" && answer.pane ? answer.pane : null;
    of.outside = of.pane === null;
  }
  // Where Hide keeps the plan of the conversation's pane, read before a write or a command; none while no answer said.
  if (typeof answer?.plan_record === "string") of.plan = answer.plan_record;
  return answer;
}

/** Every text the conversation's messages hold for the model, what a plugin gave it among them. */
async function said(state, of) {
  const answer = await withBudget(state.ctx.session.context({ sessionID: of.key }), LOOKUP_BUDGET_MS);
  return JSON.stringify(answer?.data ?? answer ?? null);
}

/**
 * Whether a conversation holds `guidance` already, and its Memory index: given by an earlier server, copied by a fork, or
 * gone since a compaction. A conversation that cannot be read is taken for one that holds nothing.
 */
async function holds(state, of, guidance) {
  if (of.memoryStarted === null || (guidance && !of.guided.has(guidance))) {
    const messages = await said(state, of);
    const within = (text) => messages.includes(JSON.stringify(text).slice(1, -1));
    of.memoryStarted ??= within(MEMORY_START);
    if (guidance && within(safe(guidance))) of.guided.add(guidance);
  }
  return !guidance || of.guided.has(guidance);
}

/**
 * The guidance of the terminal that speaks for a conversation: the pane's Hide named, or where it named none the last
 * terminal whose word Hide has not taken yet, or where it did not answer the pane's it named before.
 */
function guidanceOf(of, answer) {
  const terminals = [...of.terminals.entries()].reverse();
  const named = answer === null ? of.pane : answer.pane;
  const [, speaker] =
    terminals.find(([at, each]) => named && (each.pane ?? at) === named) ?? terminals.find(([, each]) => !named && each.pane === null) ?? [];
  return speaker?.guidance ?? null;
}

/** Waits for the pane that comes to this conversation, if one does, until Hide knows of it. */
async function placed(of, deadline) {
  if (!globalThis[IN_PANES] || of.pane !== null) return;
  if (await of.claimed.within(CLAIM_WAIT_MS)) await of.told.within(deadline - PROMPT_SHARE_MS - Date.now());
  else of.told.come();
}

/**
 * A person's prompt: the session guidance and the Memory index while the conversation holds none, the prompt's Memory
 * cards and the letters due, written as a message of its own that OpenCode takes in ahead of the prompt.
 */
async function onPrompt(state, event) {
  const deadline = Date.now() + BUDGETS.prompt;
  const { sessionID, prompt } = event;
  if (typeof prompt?.text !== "string" || (await parentOf(state, sessionID)) !== null) return;
  const of = conversation(state, sessionID);
  // Two prompts at once are given one after the other, so neither has what the other got.
  const given = of.prompted.then(() => give(state, of, event, deadline));
  of.prompted = given.catch(() => {});
  await given;
}

async function give(state, of, event, deadline) {
  const { sessionID, prompt } = event;
  await placed(of, deadline);
  const first = !(await holds(state, of, guidanceOf(of, null)));
  const memoryFirst = !of.memoryStarted;
  const question = { prompt: clip(prompt.text), cwd: state.folder, first, memory_first: memoryFirst };
  const answer = await ask(state, of, "prompt", question, deadline - Date.now());
  // The guidance came with the terminal's own word, so a Hide that is late to take that word or to answer costs a first
  // prompt its letters, which come with a tool's result, and never its guidance.
  let guidance = guidanceOf(of, answer);
  // A terminal that opens with a prompt sends it while its guidance is still being read.
  if (answer?.pane && guidance === null && (await of.briefed.within(deadline - Date.now()))) guidance = guidanceOf(of, answer);
  if (await holds(state, of, guidance)) guidance = null;
  const context = answer?.pane && typeof answer.context === "string" ? answer.context : "";
  let letters = answer?.pane ? strings(answer.letters) : [];
  // A letter Hide already took is never given twice: what came with it stays Hide's to give again.
  const again = letters.some((letter) => handed(of, letter));
  if (again) letters = [];
  const text = [guidance, again ? "" : context].filter(Boolean).join("\n\n");
  if (!text) return;
  const admitted = await state.ctx.session.synthetic({ sessionID, text: reminder(text), delivery: event.delivery, resume: false });
  if (guidance) of.guided.add(guidance);
  if (memoryFirst && answer?.memory_start === true && !again) of.memoryStarted = true;
  const id = (admitted?.data ?? admitted)?.id;
  if (letters.length === 0 || typeof id !== "string") return;
  // OpenCode can take the message in before it answers for it.
  if (state.delivered.delete(id)) confirm(state, of, letters);
  else hand(of, id, { letters });
}

/** Keeps letters given with `key` until OpenCode stored the message that carries them. */
function hand(of, key, handover) {
  remember(of.handovers, key, { ...handover, at: Date.now() }, HANDOVER_LIMIT);
}

/** Whether the conversation has a letter, or gets it with a message OpenCode still holds. */
function handed(of, letter) {
  return of.confirmed.has(letter) || of.confirming.has(letter) || [...of.handovers.values()].some((each) => each.letters.includes(letter));
}

/** Whether letters given to the conversation still wait for their receipt: those are not given twice. */
function handedOver(of) {
  for (const [key, handover] of of.handovers) if (Date.now() - handover.at > HANDOVER_AGE_MS) of.handovers.delete(key);
  return of.handovers.size > 0 || of.confirming.size > 0;
}

/** Only a confirmation Hide answered counts: a letter it did not take comes again. */
function confirm(state, of, letters) {
  for (const letter of letters) of.confirming.add(letter);
  const all = [...of.confirming];
  let reports = state.receipts.get(of.key);
  if (!reports) remember(state.receipts, of.key, (reports = new Reports(state.asker)), CONVERSATION_LIMIT);
  reports.tell("confirm", { session_id: of.key, letters: all }, {
    as: of.as,
    then: (answer) => {
      for (const letter of strings(answer?.confirmed)) remember(of.confirmed, letter, true, CONFIRMED_LIMIT);
      for (const letter of all) of.confirming.delete(letter);
    },
  });
}

/** The guards' refusal of a call, in its reason; every other outcome lets it run. */
async function onTool(state, event) {
  const { tool, input, sessionID } = event;
  const of = conversation(state, await rootOf(state, sessionID));
  const command = tool === "shell" && typeof input?.command === "string" ? input.command : null;
  // Whose the command is that OpenCode is about to run: what it hands on as it starts one does not say.
  if (command !== null) remember(state.calls, event.id, { command, of, sessionID }, CALL_LIMIT);
  const question = guardQuestion(tool, input, !of.outside, (bound) => planBounds(of.plan, of.planSeen, bound));
  if (question === null) return null;
  // OpenCode runs a command in a folder below the conversation's own, never the server's.
  const folder = command !== null && typeof input.workdir === "string" && input.workdir ? input.workdir : ".";
  const cwd = typeof state.folder === "string" ? path.resolve(state.folder, folder) : undefined;
  const answer = await ask(state, of, "tool", { ...question, cwd }, BUDGETS.tool);
  if (typeof answer?.deny !== "string" || !answer.deny) return null;
  state.calls.delete(event.id);
  return answer.deny;
}

/** The letters due while the conversation works, after a tool's own result. */
async function onResult(state, event) {
  state.calls.delete(event.id);
  // What a script called goes to the script: it is no message of the conversation, and the script's own result is.
  if (event.codemode || event.status !== "completed" || !Array.isArray(event.result?.content)) return;
  if ((await parentOf(state, event.sessionID)) !== null) return;
  const of = conversation(state, event.sessionID);
  if (of.outside || of.asking || handedOver(of)) return;
  of.asking = true;
  try {
    const answer = await ask(state, of, "letters", {}, BUDGETS.letters);
    if (typeof answer?.context !== "string" || !answer.context) return;
    const letters = strings(answer.letters);
    if (letters.some((letter) => handed(of, letter))) return;
    const text = reminder(answer.context);
    if (letters.length > 0) hand(of, event.id, { letters, text });
    event.result = { ...event.result, content: [...event.result.content, { type: "text", text }] };
  } finally {
    of.asking = false;
  }
}

/**
 * What a conversation's command runs with, so a `hide` command in it speaks for the pane that shows the conversation.
 * The terminal that opened it last gave it the variables of a pane that may show another by now.
 */
function onCommand(state, event) {
  const env = event.env;
  let calls = [...state.calls].filter(([, call]) => call.command === event.command);
  // The same command of two conversations at once is told apart by the terminal that gave its variables.
  const beside = calls.filter(([, call]) => call.of.pane && call.of.pane === env?.HIDE_PANE_ID);
  if (new Set(calls.map(([, call]) => call.of)).size > 1 && beside.length > 0) calls = beside;
  const whose = new Set(calls.map(([, call]) => call.of));
  // A person's own `!command` is nobody's call, and a pane of another Hide's is not this one's to name.
  const another = env?.HIDE_INSTALL && INSTALL !== undefined && env.HIDE_INSTALL !== INSTALL;
  if (whose.size === 0 || !env || another) return;
  const [of] = whose;
  state.calls.delete(calls[0][0]);
  // Where the two are not told apart, neither is said to be the other.
  const pane = whose.size === 1 ? of.pane : null;
  for (const name of PANE_NAMES) env[name] = undefined;
  if (pane) Object.assign(env, { HIDE_PANE_ID: pane, HIDE_SESSION: of.key, HIDE_STATE_DIR: STATE_DIR, HIDE_INSTALL: INSTALL });
}

/** OpenCode's events: a session's line, the messages letters wait for, and what takes messages out of a conversation. */
function onEvent(state, event) {
  const data = event?.data ?? {};
  const of = state.conversations.get(data.sessionID);
  switch (event?.type) {
    case "session.created":
      remember(state.parents, data.sessionID, data.parentID ?? null, CONVERSATION_LIMIT * 4);
      return;
    case "session.inbox.delivered":
      if (!of?.handovers.has(data.inboxID)) {
        remember(state.delivered, data.inboxID, true, CALL_LIMIT);
        return;
      }
      confirm(state, of, of.handovers.get(data.inboxID).letters);
      of.handovers.delete(data.inboxID);
      return;
    case "session.tool.success": {
      const handover = of?.handovers.get(data.id);
      if (!handover) return;
      of.handovers.delete(data.id);
      // Another plugin may have replaced the result, Hide's text too: letters it took out never reached the model.
      const kept = Array.isArray(data.content) && data.content.some((part) => typeof part?.text === "string" && part.text.includes(handover.text));
      if (kept) confirm(state, of, handover.letters);
      return;
    }
    case "session.execution.succeeded":
    case "session.execution.failed":
    case "session.execution.interrupted":
      // What no stored result carried stays Hide's to give again; a message OpenCode still holds comes with the next turn.
      for (const [key, handover] of of?.handovers ?? []) if (handover.text) of.handovers.delete(key);
      for (const [id, call] of state.calls) if (call.sessionID === data.sessionID) state.calls.delete(id);
      return;
    case "session.compaction.ended":
    case "session.revert.committed":
      if (of) Object.assign(of, { guided: new Set(), memoryStarted: null });
      return;
  }
}

/** What a terminal of a pane says ({@link RPC}). */
function onShows(state, input) {
  globalThis[IN_PANES] = true;
  if (typeof input?.session !== "string" || typeof input.at !== "string") return;
  const of = conversation(state, input.session);
  const before = of.terminals.get(input.at);
  if (input.left === true) {
    of.terminals.delete(input.at);
    // Another terminal's pane that shows it speaks for it again.
    if (before?.pane && before.pane === of.pane) of.pane = [...of.terminals.values()].at(-1)?.pane ?? null;
    return;
  }
  const pane = typeof input.pane === "string" ? input.pane : null;
  const guidance = typeof input.guidance === "string" ? input.guidance : null;
  remember(of.terminals, input.at, { pane, guidance }, TERMINAL_LIMIT);
  of.outside = false;
  if (INSTALL !== undefined) of.as.HIDE_INSTALL = INSTALL;
  if (guidance) of.briefed.come();
  if (pane) {
    of.pane = pane;
    of.told.come();
  } else if (!before) {
    of.pane = null;
    of.told = signal();
  }
  of.claimed.come();
}

async function setup(ctx) {
  if (!helperPresent()) return undefined;
  // The server's own pane variables are those of the pane that started it, and would be a conversation's wherever its
  // terminal gave it none. A terminal that serves itself has its own.
  if (process.argv.includes("--service")) for (const name of [...PANE_NAMES, PROGRAM_NAME]) delete process.env[name];
  const env = { ...process.env };
  for (const name of PANE_NAMES) delete env[name];
  const state = {
    ctx,
    folder: ctx.location?.directory,
    asker: new Asker(env),
    conversations: new Map(),
    parents: new Map(),
    calls: new Map(),
    delivered: new Map(),
    receipts: new Map(),
  };
  const events = new AbortController();
  // A part of OpenCode that is gone takes its own hook along and no other.
  const quiet = async (register) => {
    try {
      await register();
    } catch {}
  };
  await quiet(() => ctx.rpc.register(RPC, { shows: async (input) => (onShows(state, input), {}) }));
  await quiet(() =>
    ctx.session.hook("prompt", async (event) => {
      await withBudget(onPrompt(state, event), BUDGETS.prompt + 3 * LOOKUP_BUDGET_MS);
    }),
  );
  await quiet(() =>
    ctx.tool.hook("execute.before", async (event) => {
      const reason = await withBudget(onTool(state, event), BUDGETS.tool + 2 * LOOKUP_BUDGET_MS);
      // The one error this half raises: OpenCode hands its text to the model.
      if (reason) throw new Error(reason);
    }),
  );
  await quiet(() =>
    ctx.tool.hook("execute.after", async (event) => {
      await withBudget(onResult(state, event), BUDGETS.letters + LOOKUP_BUDGET_MS);
    }),
  );
  await quiet(() =>
    ctx.shell.hook("create.before", (event) => {
      try {
        onCommand(state, event);
      } catch {}
    }),
  );
  void quiet(async () => {
    for await (const event of ctx.event.subscribe({ signal: events.signal })) {
      try {
        onEvent(state, event);
      } catch {}
    }
  });
  return () => {
    events.abort();
    state.asker.close();
  };
}

export default { id: NAME, setup };
