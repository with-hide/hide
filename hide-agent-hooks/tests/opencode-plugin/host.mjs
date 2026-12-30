// A stand-in for OpenCode 2.6.7 as Hide's plugin meets it (measured 2026-12-28): one shared server with a plugin
// instance for each folder, which hands a plugin call to the instance of the folder it names and every event to all of
// them, and terminals that each show one conversation at a time and hold what the server told them.
//
// `tests/it/opencode_plugin.rs` writes the two halves and the stand-in helper and runs the tests with HIDE_TEST_PLUGIN
// (the halves' folder) and HIDE_TEST_KIT (the helper's), and for the real helper with the project's folder,
// HIDE_TEST_PROJECT, and the state folder of the Hide that answers, HIDE_TEST_STATE.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";

const PLUGIN = process.env.HIDE_TEST_PLUGIN;
export const KIT = process.env.HIDE_TEST_KIT;
export const HELPER = path.join(KIT, "hide-agent-hooks");
export const PROJECT = process.env.HIDE_TEST_PROJECT ?? "/checkouts/fixture";
export const HOME = "/server/fixture";
const STATE = process.env.HIDE_TEST_STATE ?? "/captured-state";

/** Waits for `ready` to give something, for as long as a loaded machine may take. */
export async function until(what, ready) {
  for (const end = Date.now() + 20000; Date.now() < end; await sleep(10)) {
    const found = ready();
    if (found) return found;
  }
  assert.fail(`${what} never came: ${JSON.stringify(calls().map(({ operation, pane, question }) => [operation, pane, question]))}`);
}

function put(name, value) {
  writeFileSync(path.join(KIT, `${name}.part`), JSON.stringify(value));
  renameSync(path.join(KIT, `${name}.part`), path.join(KIT, name));
}

/** What the helper answers by operation, beside what Hide itself would: `say`, `hold` (seconds), `exit`,
 *  `closed`, and `late`, the seconds before it hears the question at all. */
export const answers = (by) => put("answers.json", by);
/** The letters due for each pane. */
export const letters = (due) => put("letters.json", due);

export function calls(operation) {
  const file = path.join(KIT, "calls.jsonl");
  const lines = existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean) : [];
  return lines.map((line) => JSON.parse(line)).filter((call) => !operation || call.operation === operation);
}

/** The guardrails policy the core writes for this machine, with a protection on or none. */
export function policy(on) {
  const file = path.join(homedir(), ".hide", "agent-hooks", "guardrails.json");
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify({ version: 1, projects: on ? [{ root: PROJECT, rules: { files: true } }] : [] }));
}

class Bus {
  subscribers = new Set();
  on(subscriber) {
    this.subscribers.add(subscriber);
    return () => this.subscribers.delete(subscriber);
  }
  emit(event) {
    for (const subscriber of [...this.subscribers]) subscriber(event);
  }
}

export class OpenCode {
  sessions = new Map();
  messages = new Map();
  running = new Set();
  asking = new Map();
  instances = new Map();
  events = new Bus();
  streams = new Set();
  terminals = [];
  /** What the terminals' own plugin sent as a person's prompt, with what the model reads before it. */
  asked = [];
  made = 0;
  /** Whether the server read the settings of the folder. */
  settings = true;
  // What terminals said that no server half took.
  unheard = 0;

  /** `budgets` are the plugin's own limits, generous unless a test is about one. */
  static async start(t, budgets = 20000) {
    for (const name of ["calls.jsonl", "shown.json", "letters.json", "answers.json", "plan.json"]) rmSync(path.join(KIT, name), { force: true });
    policy(false);
    const host = new OpenCode();
    host.folder = mkdtempSync(path.join(KIT, "plugin-"));
    for (const half of ["server.js", "tui.js"]) {
      const text = readFileSync(path.join(PLUGIN, half), "utf8");
      const limited = text.replace(/BUDGETS = (\{.*?\});/, (_, table) => `BUDGETS = ${table.replace(/:\d+/g, `:${budgets}`)};`);
      assert.equal(limited === text, half === "tui.js", "the limits stand in the server half");
      writeFileSync(path.join(host.folder, half), limited);
    }
    writeFileSync(path.join(host.folder, "package.json"), '{"type":"module"}');
    t.after(() => host.close());
    await host.serve();
    return host;
  }

  /** The server starts, or starts again: every instance is made anew, and the terminals hear that it is there. */
  async serve() {
    for (const { cleanup } of this.instances.values()) cleanup?.();
    this.instances.clear();
    this.made += 1;
    // The server has the variables of the pane that started it.
    Object.assign(process.env, { HIDE_PANE_ID: "w1:p1", HIDE_CAP_REF: "/capabilities/first", HIDE_INSTALL_CLI: "/first/hide", HIDE_OPENCODE_MODEL: "acme/first" });
    process.argv.push("--service");
    try {
      for (const folder of [HOME, PROJECT]) await this.instance(folder);
    } finally {
      process.argv.pop();
    }
    const left = ["HIDE_PANE_ID", "HIDE_CAP_REF", "HIDE_INSTALL_CLI", "HIDE_OPENCODE_MODEL"].filter((name) => name in process.env);
    assert.deepEqual(left, [], "the server keeps no pane's variables");
    this.events.emit({ type: "server.connected", data: {} });
  }

  async instance(directory) {
    const instance = { directory, hooks: {} };
    const hook = (domain) => async (name, callback) => {
      instance.hooks[`${domain}.${name}`] = callback;
    };
    const ctx = {
      location: { directory },
      rpc: {
        register: async (definition, handlers) => {
          assert.deepEqual(Object.keys(handlers), Object.keys(definition.methods));
          instance.handlers = handlers;
        },
      },
      session: {
        hook: hook("session"),
        get: async ({ sessionID }) => this.sessions.get(sessionID),
        context: async ({ sessionID }) => this.messages.get(sessionID) ?? [],
        synthetic: async (input) => {
          assert.equal(input.resume, false, "Hide's words start no turn");
          assert.equal(input.description, undefined, "and draw no line on the screen");
          const id = `msg_${(this.messages.get(input.sessionID)?.length ?? 0) + 1}_${this.made}`;
          this.messages.set(input.sessionID, [...(this.messages.get(input.sessionID) ?? []), { id, type: "synthetic", text: input.text }]);
          return { id };
        },
      },
      tool: { hook: hook("tool") },
      shell: { hook: hook("shell") },
      event: { subscribe: ({ signal }) => this.subscribe(signal) },
    };
    this.break?.(ctx);
    // As OpenCode does, a file loaded for a folder is a module of its own.
    const { default: server } = await import(`${pathToFileURL(path.join(this.folder, "server.js")).href}?${directory}${this.made}`);
    instance.cleanup = await server.setup(ctx);
    this.instances.set(directory, instance);
  }

  async *subscribe(signal) {
    const queue = [];
    const stream = { queue, taken: false };
    this.streams.add(stream);
    let wake = () => {};
    const off = this.events.on((event) => {
      queue.push(event);
      wake();
    });
    signal.addEventListener("abort", () => wake());
    try {
      while (!signal.aborted) {
        if (queue.length > 0) {
          stream.taken = false;
          yield queue.shift();
          continue;
        }
        stream.taken = true;
        await new Promise((resolve) => (wake = resolve));
      }
    } finally {
      off();
      this.streams.delete(stream);
    }
  }

  publish(type, data) {
    this.events.emit({ type, data });
  }

  /** Once every server half has done what it does with each event so far. */
  heard() {
    return until("the events taken", () => [...this.streams].every(({ queue, taken }) => taken && queue.length === 0));
  }

  /**
   * A terminal in pane `id`, or outside every pane, showing the conversation `sessionID` or its start screen, started
   * with the variables `env` and the words `argv`. As OpenCode does, it shows and sends nothing before the plugin is set
   * up; `opened` is that, so a test can look at what stands by then.
   */
  async terminal(id, sessionID, env = {}, argv = []) {
    const view = { sessionID, mode: "base", pending: [], focused: { plainText: "" }, toasts: [] };
    const names = { ...(id ? { HIDE_PANE_ID: id, HIDE_STATE_DIR: STATE } : {}), ...env };
    Object.assign(process.env, names);
    const root = (session) => (this.sessions.get(session)?.parentID ? root(this.sessions.get(session).parentID) : session);
    const api = {
      location: { directory: PROJECT },
      client: {
        plugin: { list: async () => ({ location: {}, data: this.settings ? [{ id: "hide.server" }] : [] }) },
        model: { default: async () => ({ location: {}, data: this.defaultModel ?? null }) },
        session: {
          create: async ({ location, model }) => {
            assert.deepEqual(location, { directory: PROJECT });
            if (this.refuses) throw new Error(this.refuses);
            const made = `ses_made_${this.sessions.size}`;
            this.create(made, undefined, { model });
            return { id: made };
          },
          fork: async ({ sessionID: from }) => {
            if (this.refuses) throw new Error(this.refuses);
            this.create("ses_forked", undefined, { fork: { sessionID: from } });
            return { id: "ses_forked" };
          },
          prompt: async ({ sessionID: to, text }) => {
            const given = await this.prompt(to, text);
            this.asked.push({ sessionID: to, text, given, model: this.sessions.get(to).model });
          },
        },
        rpc: () => ({
          shows: async (input, options) => {
            const instance = this.instances.get(options?.location?.directory);
            if (this.deaf || !instance?.handlers) {
              this.unheard += 1;
              throw new Error("no plugin at that location");
            }
            // As it crosses the wire.
            return instance.handlers.shows(JSON.parse(JSON.stringify(input)));
          },
        }),
      },
      renderer: {
        get currentFocusedRenderable() {
          return view.focused;
        },
        destroy: () => (view.destroyed = true),
      },
      keymap: {
        mode: { current: () => view.mode },
        pending: () => view.pending,
      },
      ui: {
        router: {
          current: () => (view.sessionID ? { type: "session", sessionID: view.sessionID } : { type: "home" }),
          navigate: (to) => (view.sessionID = to.sessionID),
        },
        toast: { show: (toast) => view.toasts.push(toast) },
      },
      data: {
        session: {
          get: (session) => this.sessions.get(session),
          root,
          family: (session) => [...this.sessions.keys()].filter((each) => root(each) === root(session)),
          status: (session) => (this.running.has(session) ? "running" : "idle"),
          permission: { list: (session) => this.asking.get(`permission ${session}`) },
          form: { list: (session) => this.asking.get(`form ${session}`) },
        },
        listen: (listener) => this.events.on((event) => listener({ details: event })),
      },
    };
    view.api = api;
    const { default: tui } = await import(`${pathToFileURL(path.join(this.folder, "tui.js")).href}?${id}${this.terminals.length}`);
    this.terminals.push(view);
    // The file is loaded and the first of its setup runs before anything else does.
    process.argv.push(...argv);
    const setup = tui.setup(api);
    process.argv.splice(process.argv.length - argv.length, argv.length);
    view.left = Object.keys(names).filter((name) => name in process.env);
    for (const name of Object.keys(names)) delete process.env[name];
    view.opened = Promise.resolve(setup).then((cleanup) => (view.cleanup = cleanup));
    if (!setup?.then) await view.opened;
    return view;
  }

  /** A conversation, or that of a subagent `parentID` started. */
  create(sessionID, parentID, info = {}) {
    this.sessions.set(sessionID, { id: sessionID, parentID, location: { directory: PROJECT }, ...info });
    this.publish("session.created", { sessionID, parentID, ...info });
  }

  run(sessionID) {
    this.running.add(sessionID);
    this.publish("session.execution.started", { sessionID });
  }

  rest(sessionID, how = "succeeded", error = undefined) {
    this.running.delete(sessionID);
    this.publish(`session.execution.${how}`, { sessionID, ...(error ? { error } : {}) });
  }

  /** The person's prompt: what the model reads before the person's words, or null. */
  async prompt(sessionID, text = "fix the bug") {
    const before = this.messages.get(sessionID)?.length ?? 0;
    const event = { sessionID, messageID: "msg_p", prompt: { text, files: [] }, delivery: "steer" };
    await this.instances.get(this.sessions.get(sessionID)?.location.directory ?? PROJECT).hooks["session.prompt"](event);
    assert.equal(event.prompt.text, text, "the person's words are theirs");
    const [added, ...more] = (this.messages.get(sessionID) ?? []).slice(before);
    assert.deepEqual(more, []);
    if (added) this.publish("session.inbox.delivered", { sessionID, inboxID: added.id });
    return added?.text ?? null;
  }

  /** A tool call: its refusal, or null where it may run. */
  async call(sessionID, tool, input, id = "call_1", codemode = false) {
    try {
      await this.instances.get(PROJECT).hooks["tool.execute.before"]({ tool, sessionID, id, input, codemode });
      return null;
    } catch (error) {
      return error.message;
    }
  }

  /** The variables OpenCode starts `command` with, given the ones the terminal left for the conversation. */
  command(command, env) {
    const event = { command, cwd: PROJECT, env: { PATH: "/bin", ...env } };
    this.instances.get(PROJECT).hooks["shell.create.before"](event);
    return Object.fromEntries(Object.entries(event.env).filter(([name, value]) => name.startsWith("HIDE_") && value !== undefined));
  }

  /** A call's result as the model reads it, and as OpenCode then stores it. */
  async result(sessionID, id = "call_1", { codemode = false, status = "completed", stored = (content) => content } = {}) {
    const event = { tool: "shell", sessionID, id, codemode, status, result: { output: "RESULT", content: [{ type: "text", text: "RESULT" }] } };
    await this.instances.get(PROJECT).hooks["tool.execute.after"](event);
    this.publish("session.tool.success", { sessionID, id, content: stored(event.result.content) });
    return event.result.content.map((part) => part.text);
  }

  close() {
    for (const { cleanup } of [...this.terminals, ...this.instances.values()]) cleanup?.();
    rmSync(this.folder, { recursive: true, force: true });
  }
}

/** Waits until Hide took that `pane` shows `sessionID`, and the server half heard so. */
export async function shows(pane, sessionID) {
  await until(`${pane} showing ${sessionID}`, () =>
    calls("session").some((call) => call.pane === pane && call.question.session_id === sessionID),
  );
  await until("the counts that follow", () => calls("subagents").some((call) => call.pane === pane && call.question.session_id === sessionID));
}

export { sleep };
