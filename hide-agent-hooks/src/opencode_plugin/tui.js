// Hide's plugin for OpenCode 2, its terminal half, written by Hide's install kit (hide-agent-hooks).
// An edit is kept and shown as edited in Settings; Reinstall puts Hide's back.
//
// It runs in the terminal, so in a pane of Hide's it is that pane's: it tells Hide which conversation the pane shows,
// by a new one, a tab, a fork or a resume alike, and what that conversation does. The server half (`server.js`, beside
// it) gives the conversation its guidance and letters. Outside a pane, or with no helper, it does nothing.
//
// Everything it tells is read from what OpenCode holds now, a few times a second, and never added up from events, so an
// event that was missed while the server started again is told at the next look.
//
// OpenCode takes no model and no effort on its command line, so a start with one is this half's to make: OpenCode shows
// nothing and sends nothing before each plugin is set up, and by then the conversation stands with what was chosen.

import { readFileSync, rmSync } from "node:fs";
import { Asker, BUDGETS, CHOICE, INSTALL, NAME, RPC, Reports, helperPresent, remember, withBudget } from "./server.js";

// How often the terminal is looked at: a prompt typed right after a letter's line must find the pane's word told.
const LOOK_EVERY_MS = 100;
// How long a turn that stopped with no word of its end is taken to go on: a server that starts again forgets what runs
// before it takes the turn up again, and an end announced meanwhile would be a false one.
const UNSAID_END_MS = 2000;
const SAY_BUDGET_MS = 1000;
// While the server half does not answer, as where it could not load, its word waits twice as long each time, up to this.
const SAY_AGAIN_MS = 15000;
const CHILD_LIMIT = 64;
// How long the start waits for OpenCode's server to read its settings and make its conversation, and how often it looks.
const OPEN_BUDGET_MS = 20000;
const OPEN_EVERY_MS = 50;
// The longest failure a report carries, which the helper cuts to its first line.
const FAILURE_LIMIT = 2000;
// The prompt's file holds it as the start's own word would have.
const PROMPT_OPTION = "--prompt=";

/**
 * A terminal in front of one of this Hide's panes: not one a conversation's command started, which carries that
 * conversation's name, and not one in a pane of another Hide on the account.
 */
function managed(env) {
  const own = !env.HIDE_INSTALL || INSTALL === undefined || env.HIDE_INSTALL === INSTALL;
  return Boolean(env.HIDE_PANE_ID) && !env.HIDE_SESSION && own && helperPresent();
}

/**
 * Whether something stands over the empty prompt and takes its keys, which the screen can show without a trace: a
 * dialog in a mode of its own, the terminal pane and the diff panel, which take the focus, or a key that waits for its
 * second. A draft is on the screen for anyone to read; one of blanks alone is not. Undefined where OpenCode does not
 * say, so that nothing is claimed.
 */
function covered(api) {
  let mode, waiting, words;
  try {
    mode = api.keymap.mode.current();
    waiting = api.keymap.pending();
    if (!("currentFocusedRenderable" in api.renderer)) return undefined;
    words = api.renderer.currentFocusedRenderable?.plainText;
  } catch {
    return undefined;
  }
  if (typeof mode !== "string" || !Array.isArray(waiting)) return undefined;
  if (typeof words !== "string") return true;
  if (words.trim() !== "") return mode !== "base" && mode !== "autocomplete";
  return words !== "" || mode !== "base" || waiting.length > 0;
}

/** Whether the conversation, or a subagent of it, waits for the person's answer or permission. */
function asks(api, family) {
  const { permission, form } = api.data.session;
  return family.some((id) => permission.list(id)?.length > 0 || form.list(id, api.data.session.get(id)?.location)?.length > 0);
}

/**
 * The pane's turn: waiting for the person, at work, or resting as its last turn left it. A cover is told at rest alone,
 * when a letter would be rung; a conversation at work takes its letters with a tool's result.
 */
function turnOf(state, api, root, family) {
  const now = Date.now();
  if (api.data.session.status(root) === "running") Object.assign(state, { ran: now, rest: "done" });
  if (asks(api, family)) return "waiting";
  if (state.ran === now || (!state.ended && now - state.ran < UNSAID_END_MS)) return "working";
  if (state.ended === "interrupted") state.rest = "idle";
  return covered(api) ? "waiting" : state.rest;
}

/** The subagents at work, oldest first, and how many of those seen at work ended since. */
function subagents(state, api, root, family) {
  for (const id of family) {
    if (id === root) continue;
    const busy = api.data.session.status(id) === "running";
    let child = state.children.get(id);
    if (!busy) {
      if (child) child.busy = false;
      continue;
    }
    const info = api.data.session.get(id);
    child ??= { started: info?.time?.created ?? Date.now() };
    Object.assign(child, { busy, kind: info?.agent || undefined, task: info?.title || undefined });
    // One still at work is never forgotten: it would leave the count while it works.
    if (!state.children.has(id)) remember(state.children, id, child, CHILD_LIMIT, (each) => each.busy);
  }
  // OpenCode lets go of a session that was removed.
  for (const [id, child] of state.children) if (!family.includes(id)) child.busy = false;
  const running = [...state.children]
    .filter(([, child]) => child.busy)
    .map(([id, child]) => ({ id, kind: child.kind, task: child.task, started_unix_ms: child.started }))
    .sort((a, b) => a.started_unix_ms - b.started_unix_ms);
  return { working: running.length, done: state.children.size - running.length, running };
}

/** What this terminal was started with, once: none of it is left for a file loaded again or a program. */
function takeStart() {
  const start = {};
  for (const [key, name] of Object.entries(CHOICE)) {
    if (process.env[name]) start[key] = process.env[name];
    delete process.env[name];
  }
  return Object.keys(start).length ? start : null;
}

const folderHere = (api) => ({ directory: api.location?.directory ?? process.cwd() });

/**
 * Once OpenCode's server has read the settings of this folder, or at `end`. Until then it offers the models of any
 * provider whose key is in the environment and none of the person's own, so a first prompt would go to another one. Its
 * list of plugins is empty until that moment, and holds Hide's from then on.
 */
async function settled(api, end) {
  const location = folderHere(api);
  while (!(await api.client.plugin.list({ location }))?.data?.length && Date.now() < end) {
    await new Promise((resolve) => setTimeout(resolve, OPEN_EVERY_MS));
  }
}

/** The conversation such a start opens, or why there is none: a copy of the one it forks, or a new one. */
async function makeConversation(api, { model, effort, fork }) {
  const end = Date.now() + OPEN_BUDGET_MS;
  if (fork) return answered(api.client.session.fork({ sessionID: fork }), end);
  const location = folderHere(api);
  let chosen;
  if (model) {
    const [providerID, ...id] = model.split("/");
    if (!providerID || !id.join("/")) throw new Error("OpenCode names a model with its provider first, as provider/model");
    chosen = { providerID, id: id.join("/") };
  }
  // An effort is one of a model's, and a server that just started does not know its default model yet.
  if (!chosen) await settled(api, end);
  while (!chosen) {
    const { data } = (await api.client.model.default({ location })) ?? {};
    if (data) chosen = { providerID: data.providerID, id: data.id };
    else if (Date.now() > end) throw new Error("OpenCode has no default model to take the effort");
    else await new Promise((resolve) => setTimeout(resolve, OPEN_EVERY_MS));
  }
  return answered(api.client.session.create({ location, model: effort ? { ...chosen, variant: effort } : chosen }), end);
}

/** The conversation `making` made, by `end`. */
async function answered(making, end) {
  const late = new Promise((_, reject) => setTimeout(reject, end - Date.now(), new Error("OpenCode's server did not answer")).unref?.());
  const made = await Promise.race([making, late]);
  return made?.data ?? made;
}

/** Ends the program before it sent anything, its terminal given back first so that the words stand in the pane. */
function refuse(api, { model, effort, fork }, error) {
  const asked = [model && `the model ${model}`, effort && `the effort ${effort}`];
  const what = fork ? "a copy of the conversation to fork" : asked.filter(Boolean).join(" and ");
  try {
    api.renderer.destroy();
  } catch {}
  process.stderr.write(`hide: OpenCode could not start with ${what}: ${error?.message ?? error}. Nothing was sent.\n`);
  process.exit(1);
}

function setup(api) {
  const start = takeStart();
  const watch = watchPane(api);
  if (start) return open(api, start, watch).then(() => watch?.close);
  // OpenCode sends the command line's prompt as soon as it knows any model.
  if (!watch || !process.argv.some((word) => word.startsWith(PROMPT_OPTION))) return watch?.close;
  return settled(api, Date.now() + OPEN_BUDGET_MS).catch(() => {}).then(() => watch.close);
}

/** The words of the start's first prompt, whose file goes once it is read; nothing without one. */
function takePrompt({ file }) {
  if (!file) return "";
  const word = readFileSync(file, "utf8");
  rmSync(file, { force: true });
  return word.slice(word.startsWith(PROMPT_OPTION) ? PROMPT_OPTION.length : 0);
}

/**
 * Opens the conversation this start asked for, and gives it the first prompt in the person's words. That one is not on
 * the command line, from where OpenCode sends it when its start screen first shows, which here is the first `/new`.
 */
async function open(api, start, watch) {
  let made, text;
  try {
    text = takePrompt(start);
    made = await makeConversation(api, start);
  } catch (error) {
    return refuse(api, start, error);
  }
  api.ui.router.navigate({ type: "session", sessionID: made.id });
  // The server half hears whose the conversation is before its first prompt.
  await watch?.show(made.id);
  if (!text) return;
  // Not waited for: OpenCode draws the conversation once this is done, and the prompt waits for Hide.
  Promise.resolve(api.client.session.prompt({ sessionID: made.id, text })).catch((error) => {
    api.ui.toast.show({ variant: "error", title: "Hide could not send the first prompt", message: String(error?.message ?? error) });
  });
}

/** Tells Hide what this pane shows and does; undefined outside a pane. */
function watchPane(api) {
  // The terminal's environment is its pane's for as long as it runs.
  const env = { ...process.env };
  if (!managed(env)) return undefined;
  const asker = new Asker(env);
  const reports = new Reports(asker);
  const rpc = api.client.rpc(RPC);
  const state = {
    // The conversation the pane shows, which stays the last one it showed while the terminal is at its start screen.
    root: null,
    pane: null,
    // When the server half is told again, which has not answered to the last word: a terminal opens before the server it
    // starts.
    sayAt: Infinity,
    unheard: 0,
    // The folder whose server half was told, which is another one once the conversation moved.
    folder: null,
    guidance: null,
    reading: false,
    children: new Map(),
    counted: null,
    turn: null,
    rest: "idle",
    // When it was last seen at work, and how OpenCode said that turn ended.
    ran: 0,
    ended: null,
    // Why it failed, in OpenCode's words.
    failed: undefined,
  };
  // OpenCode runs the server half once for each folder, and hands a call to the one of the folder it names.
  const folderOf = (root) => (root && api.data.session.get(root)?.location?.directory) || api.location?.directory || process.cwd();
  const say = (words) => {
    const { root, folder } = state;
    return withBudget(rpc.shows({ at: env.HIDE_PANE_ID, ...(root ? { session: root } : {}), ...words }, { location: { directory: folder } }), SAY_BUDGET_MS);
  };
  const introduce = () => {
    const { root, pane, reading } = state;
    // None while it is being read, and empty where that brought nothing: a prompt waits for what is on its way alone.
    const guidance = state.guidance ?? (reading ? null : "");
    Object.assign(state, { sayAt: Infinity, folder: folderOf(root) });
    return say({ pane, guidance }).then((answer) => {
      state.unheard = answer === null ? state.unheard + 1 : 0;
      if (answer === null) state.sayAt = Date.now() + Math.min(LOOK_EVERY_MS * 2 ** state.unheard, SAY_AGAIN_MS);
    });
  };
  // What the pane said of a conversation ends as it leaves it: the next prompt there may be nobody's.
  const leave = () => {
    if (state.root) void say({ left: true });
  };
  // The session guidance, read once for the terminal; a read that failed is made again with the next conversation, and
  // once Hide took the pane's word. It begins before the pane says so, or the word would be that there is none.
  const guide = async () => {
    if (state.guidance !== null || state.reading) return;
    state.reading = true;
    const answer = await asker.ask("start", {}, BUDGETS.start);
    state.reading = false;
    if (typeof answer?.context === "string" && answer.context) state.guidance = answer.context;
    if (state.root) introduce();
  };
  const show = (root) => {
    leave();
    Object.assign(state, { root, pane: null, counted: null, turn: "idle", rest: "idle", ran: 0, ended: null, failed: undefined });
    state.children.clear();
    // First, so that the word says the guidance is on its way and not that there is none.
    void guide();
    const introduced = introduce();
    // What was to be told of the conversation before is nobody's now.
    reports.waiting.clear();
    reports.tell("session", { session_id: root, tells_cover: covered(api) !== undefined }, {
      as: { HIDE_SESSION: root },
      until: (answer) => state.root !== root || typeof answer?.pane === "string",
      then: (answer) => {
        if (state.root !== root) return;
        state.pane = answer.pane;
        void guide();
        introduce();
      },
    });
    return introduced;
  };
  const look = () => {
    const route = api.ui.router.current();
    const root = route?.type === "session" ? api.data.session.root(route.sessionID) : null;
    if (typeof root === "string" && root && root !== state.root) show(root);
    if (state.root !== null && folderOf(state.root) !== state.folder) {
      leave();
      introduce();
    }
    if (Date.now() >= state.sayAt) introduce();
    if (state.root === null) return;
    const family = [...new Set([state.root, ...api.data.session.family(state.root)])];
    const counts = subagents(state, api, state.root, family);
    const counted = JSON.stringify([counts.working, counts.done, counts.running.map(({ id, kind, task }) => [id, kind, task])]);
    if (counted !== state.counted) {
      state.counted = counted;
      reports.tell("subagents", { session_id: state.root, ...counts });
    }
    const turn = turnOf(state, api, state.root, family);
    if (turn !== state.turn) {
      state.turn = turn;
      const failed = turn === "done" && state.failed ? { ...state.failed } : undefined;
      if (failed) state.failed.again = true;
      reports.tell("turn", { session_id: state.root, turn, failed, tells_cover: covered(api) !== undefined });
    }
  };
  // A throw in a terminal's timer would end the terminal.
  const quiet = (callback) => (event) => {
    try {
      callback(event);
    } catch {}
  };
  const off = api.data.listen(
    quiet(({ details }) => {
      const data = details?.data ?? {};
      // A server that started again knows nothing of its terminals.
      if (details?.type === "server.connected") introduce();
      const [, execution] = /^session\.execution\.(.+)$/.exec(details?.type) ?? [];
      if (execution && data.sessionID === state.root) {
        state.ended = execution === "started" ? null : execution;
        const { type, message } = (execution === "failed" && data.error) || {};
        state.failed = type || message ? { kind: String(type ?? ""), message: String(message ?? "").slice(0, FAILURE_LIMIT).replace(/[\ud800-\udbff]$/, "") } : undefined;
        // A turn that fails at once is over before the next look.
        look();
      }
      // The first prompt of a conversation follows its making at once.
      if (details?.type === "session.created") look();
    }),
  );
  void guide();
  introduce();
  quiet(look)();
  const timer = setInterval(quiet(look), LOOK_EVERY_MS);
  const close = () => {
    clearInterval(timer);
    off?.();
    asker.close();
    quiet(leave)();
  };
  return { show, close };
}

export default { id: `${NAME}.tui`, setup };
