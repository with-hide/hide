// Hide's plugin for OpenCode 2, its terminal half, written by Hide's install kit (hide-agent-hooks).
// An edit is kept and shown as edited in Settings; Reinstall puts Hide's back.
//
// It runs in the terminal, so in a pane of Hide's it is that pane's: it tells Hide which conversation the pane shows,
// by a new one, a tab, a fork or a resume alike, and what that conversation does. The server half (`server.js`, beside
// it) gives the conversation its guidance and letters. Outside a pane, or with no helper, it does nothing.
//
// Everything it tells is read from what OpenCode holds now, a few times a second, and never added up from events, so an
// event that was missed while the server started again is told at the next look.

import { Asker, BUDGETS, INSTALL, NAME, RPC, Reports, helperPresent, remember, withBudget } from "./server.js";

// How often the terminal is looked at: a prompt typed right after a letter's line must find the pane's word told.
const LOOK_EVERY_MS = 100;
// How long a turn that stopped with no word of its end is taken to go on: a server that starts again forgets what runs
// before it takes the turn up again, and an end announced meanwhile would be a false one.
const UNSAID_END_MS = 2000;
const SAY_BUDGET_MS = 1000;
// While the server half does not answer, as where it could not load, its word waits twice as long each time, up to this.
const SAY_AGAIN_MS = 15000;
const CHILD_LIMIT = 64;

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

function setup(api) {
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
    say({ pane, guidance }).then((answer) => {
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
    Object.assign(state, { root, pane: null, counted: null, turn: "idle", rest: "idle", ran: 0, ended: null });
    state.children.clear();
    void guide();
    introduce();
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
      reports.tell("turn", { session_id: state.root, turn, tells_cover: covered(api) !== undefined });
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
  return () => {
    clearInterval(timer);
    off?.();
    asker.close();
    quiet(leave)();
  };
}

export default { id: `${NAME}.tui`, setup };
