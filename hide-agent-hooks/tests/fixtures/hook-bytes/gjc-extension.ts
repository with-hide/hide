// hide-extension@1 sha256=6f1514a7b2f3cbdabdf0a89fd2e419cc0ddaae892edd0dd6eeaef80cdff2c3cc
// Hide's extension for Pi and omp, written by Hide's install kit (hide-agent-hooks).
// An edit is kept and shown as edited in Settings; Reinstall puts Hide's back.
// Outside a Herdr pane, in an agent started from another Pi's or omp's shell, or when its helper is gone, it does
// nothing; inside one it acts for the pane's own TUI session, and its opener guard for every session in it.
// @ts-nocheck

import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { readFileSync, readlinkSync, statSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";

const HELPER = "/kit path/it's/hide-agent-hooks";
const ROUTE = [];
const AGENT = "gjc";
const VERSION = 1;
// A Hide Bot seat's agent, read once: the process keeps the environment the core started it with.
const SEAT = seat(process.env);

// The prompt budget is Claude Code's prompt hook's; the tool budget is the opener guard's. Both hosts wait for
// a handler far longer (omp gives up at 30 s and then blocks the tool), so these are the limits.
const BUDGETS = {"prompt":1850,"tool":2500,"letters":1500,"start":8000,"report":2000};
const TURN_TRIES = 3;
/** The longest failure a report carries, which the helper cuts to its first line. */
const FAILURE_LIMIT = 2000;
// The first omp whose extensions cannot leave its empty prompt on show under a panel of theirs (`ctx.ui.custom`): omp
// reports no dialog or panel, so an earlier one's would take a letter's line.
const OMP_COVERS = [19, 2, 0];
const SESSION_LIMIT = 512;
const CHILD_LIMIT = 64;
const ASKED_LIMIT = 16;
const PENDING_LIMIT = 16;
const PENDING_AGE_MS = 10 * 60 * 1000;
const CUSTOM_TYPE = "hide";

// How a script of Hide's that is JavaScript asks its helper, one text in each of them
// (`src/plugin/helper_call.js`): a program of its own for every question, started with no shell, which ends within the
// question's limit and answers one JSON object. Nothing here throws, whatever becomes of it.
const OUTPUT_LIMIT = 64 * 1024;
// Far inside the helper's 256 KiB input, so a pasted log never costs a prompt its letters.
const PROMPT_TEXT_LIMIT = 32 * 1024;
// Questions in flight at once in one script.
const RUNNING_LIMIT = 16;
// Any spelling of the reminder tag the model reads as one, opening or closing.
const REMINDER_TAG = /<(\s*\/?\s*system-reminder)/gi;

function helperPresent() {
  try {
    return statSync(HELPER).isFile();
  } catch {
    return false;
  }
}

/** `promise`, or null once `budgetMs` passed or it failed. */
function withBudget(promise, budgetMs) {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, Math.max(0, budgetMs), null);
    const settle = (value) => {
      clearTimeout(timer);
      resolve(value);
    };
    Promise.resolve(promise).then(settle, () => settle(null));
  });
}

/** The start of a prompt, enough for Memory's retrieval, cut where JSON can still carry it. */
function clip(text) {
  if (typeof text !== "string") return "";
  // A lone surrogate anywhere would make the JSON the helper reads invalid.
  if (typeof text.toWellFormed === "function") text = text.toWellFormed();
  if (text.length <= PROMPT_TEXT_LIMIT) return text;
  const end = PROMPT_TEXT_LIMIT - (/[\uD800-\uDBFF]/.test(text[PROMPT_TEXT_LIMIT - 1]) ? 1 : 0);
  return text.slice(0, end);
}

/** `text` with no reminder tag of its own, so it cannot close Hide's. */
const safe = (text) => text.replace(REMINDER_TAG, "<\u200b$1");
const reminder = (text) => `<system-reminder>\n${safe(text)}\n</system-reminder>`;

/**
 * The helper's answer to `agent`'s question, or null when it failed, ran out of time or said nothing usable. `asker`
 * holds the helpers at work (`running`) and how many questions got no answer since the last that did (`lost`), which
 * reaches Hide's diagnostic through the next one. `env` is the helper's environment, this process's where none is given.
 */
function askHelper(asker, agent, operation, input, budgetMs, env) {
  if (asker.running.size >= RUNNING_LIMIT) {
    asker.lost += 1;
    return Promise.resolve(null);
  }
  const lost = asker.lost;
  asker.lost = 0;
  return new Promise((resolve) => {
    let child, timer;
    let size = 0;
    let settled = false;
    const chunks = [];
    const finish = (output) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      asker.running.delete(child);
      let answer = null;
      try {
        answer = JSON.parse(output);
      } catch {}
      if (answer === null || typeof answer !== "object" || Array.isArray(answer)) {
        answer = null;
        asker.lost += 1 + lost;
      }
      resolve(answer);
    };
    const giveUp = () => {
      // A helper that never started has nothing to end.
      try {
        child.kill("SIGKILL");
      } catch {}
      finish();
    };
    try {
      child = spawn(HELPER, [agent, operation, ...ROUTE], { stdio: ["pipe", "pipe", "ignore"], env, windowsHide: true });
      child.hideOperation = operation;
      asker.running.add(child);
      timer = setTimeout(giveUp, Math.max(0, budgetMs));
      child.on("error", giveUp);
      child.stdout.on("error", giveUp);
      child.stdout.on("data", (chunk) => {
        size += chunk.length;
        if (size > OUTPUT_LIMIT) giveUp();
        else chunks.push(chunk);
      });
      child.on("close", (code) => finish(code === 0 ? Buffer.concat(chunks).toString("utf8") : undefined));
      child.stdin.on("error", () => {});
      child.stdin.end(JSON.stringify({ ...input, version: VERSION, ...(lost > 0 ? { lost } : {}) }));
    } catch {
      giveUp();
    }
  });
}

// The guard's own look at a tool call before the helper is started for it, one text in every script of Hide's that is
// JavaScript (`src/plugin/guard_look.js`), so nearly every call starts no program.

// The project guardrails' policy, which Hide's core writes for this machine: its place, and the keys any of which is a
// protection (`hide_agent_hooks::guardrails`). It is read again only when the file changes, so a machine with no
// protection on starts no helper for a file tool (PRD agent-guardrails B27).
const PROTECTIONS = {"path":[".hide","agent-hooks","guardrails.json"],"protections":["worktree_folder","base_branch","git_commands","files"]};
const POLICY = path.join(homedir(), ...PROTECTIONS.path);
const policy = {};
// A call naming the Hide global instruction always asks the helper, which refuses its write whatever the guardrails
// say (PRD memory-self-improve D-07); the name is matched as the helper's guard matches it.
const GLOBAL_INSTRUCTION = "global-instruction.md";
// The state folders the helper's guard knows: the one Hide installed this file for, `HIDE_STATE_DIR`,
// `$XDG_STATE_HOME/hide` and `~/.hide/state`.
const STATE_DIRS = [
  ROUTE[0] === "--state-dir-b64" ? Buffer.from(ROUTE[1], "base64url").toString() : "",
  process.env.HIDE_STATE_DIR ?? "",
  process.env.XDG_STATE_HOME ? path.join(process.env.XDG_STATE_HOME, "hide") : "",
  path.join(homedir(), ".hide", "state"),
].filter(Boolean);
// The tools the guards judge, by what each does, and the arguments that say to what: the guards' own list
// (`guardrails::payload::script_tools`). The rest of a write (its content) is not sent.
const GUARDED = {"shell":{"tools":["Bash","PowerShell","powershell","run_terminal_command","Shell","shell","bash","run_command","terminal"],"keys":["command","CommandLine"],"bound":"shell"},"code":{"tools":["execute_code","browser_exec","eval"],"keys":["code","language"]},"input":{"tools":["process_manage"],"keys":["data"],"bound":"shell","actions":["write","submit"]},"write":{"tools":["Edit","Write","MultiEdit","NotebookEdit","apply_patch","search_replace","write","edit","StrReplace","Delete","EditNotebook","write_to_file","replace_file_content","multi_replace_file_content","write_file","patch"],"keys":["file_path","path","notebook_path","target_file","TargetFile","AbsolutePath"],"bound":"write","lists":["paths"],"patch":["command","patch","input","patchText"]},"rewrite":{"tools":["ast_edit"],"keys":[],"bound":"write","lists":["paths"]},"remove":{"tools":["opencode_worktree_remove"],"keys":["directory"],"bound":"write"},"server":{"tools":["lsp"],"keys":["action","file","new_name","apply"],"bound":"write","actions":["rename","rename_file","code_actions","request"]},"output":{"tools":["text_to_speech"],"keys":["output_path"],"bound":"write"},"read":{"tools":["Read","read_file","read","view_file"],"keys":["file_path","path","notebook_path","target_file","TargetFile","AbsolutePath"]},"media":{"tools":["vision_analyze","video_analyze"],"keys":["image_url","video_url"],"skip":["data:","http://","https://"]}};
// Whether a shell command can hand a result to the system opener: a word of an opener and a target Hide's View shows,
// the helper's own byte test (`opener_guard::may_hold_opening`), whose reading of the call decides.
const OPENERS = {"words":["open","start","saps","invoke-item","explorer","browser","wslview"],"schemes":["http:","https:","file:"],"extensions":["html","htm","xhtml","png","jpg","jpeg","gif","webp","bmp","avif","svg","ico","pdf","md","markdown","mdx","txt","log","csv","json","yaml","yml","mp4","webm","mov"]};
const OPENER_WORD = new RegExp([...OPENERS.words, "(?:^|[^a-z0-9])ii(?![a-z0-9])"].join("|"), "i");
const VIEWABLE = new RegExp(`${OPENERS.schemes.join("|")}|\\.(?:${OPENERS.extensions.join("|")})(?![a-z0-9])`, "i");

/** Whether `text` can name the Hide global instruction, or the file a link at it points to, which is the one every
 * session is given; names are matched as the helper's guard matches them. */
function namesGlobal(text) {
  if (typeof text !== "string") return false;
  const lower = text.toLowerCase();
  if (lower.includes(GLOBAL_INSTRUCTION)) return true;
  return STATE_DIRS.some((dir) => {
    let target;
    try {
      target = readlinkSync(path.join(dir, GLOBAL_INSTRUCTION));
    } catch {
      return false;
    }
    const name = path.basename(target).toLowerCase();
    return name !== "" && lower.includes(name);
  });
}

/** What `read` makes of a small file Hide keeps, read again only when the file changed; null when it does not read. */
function readKept(file, seen, read) {
  let stat;
  try {
    stat = statSync(file);
  } catch (error) {
    return error?.code === "ENOENT" ? undefined : null;
  }
  if (stat.mtimeMs === seen.mtimeMs && stat.size === seen.size && stat.ino === seen.ino) return seen.value;
  let value = null;
  try {
    value = read(JSON.parse(readFileSync(file, "utf8"))) ?? null;
  } catch {}
  Object.assign(seen, { mtimeMs: stat.mtimeMs, size: stat.size, ino: stat.ino, value });
  return value;
}

/** Whether some project has a protection on: null when the policy is missing or does not read. */
function policyOn() {
  const on = readKept(POLICY, policy, (read) => {
    if (read?.version !== 1 || !Array.isArray(read.projects)) return null;
    return read.projects.some((project) => PROTECTIONS.protections.some((key) => project?.rules?.[key]));
  });
  return on ?? null;
}

/**
 * Whether the pane's plan waits for review, or a mission bounds what its agent may do, so that a call of the kind
 * `bound` could be refused: by the record Hide writes at each prompt and at every `hide task` command, so a plan put
 * up or approved in the middle of a turn counts from the next call. No record is no plan; one that does not read, or
 * that no answer of the helper's has placed yet, is asked about. `seen` keeps what was read there last.
 */
function planBounds(record, seen, bound) {
  if (!bound) return false;
  if (typeof record !== "string") return true;
  const bounds = readKept(record, seen, (read) => read?.bounds);
  return bounds === undefined ? false : (bounds?.[bound] ?? true);
}

/** A guarded call's arguments that say what it does to which files: a patch by the lines that name its files. */
function namedArgs(guarded, args) {
  const named = {};
  for (const key of guarded.keys) if (["string", "boolean"].includes(typeof args?.[key])) named[key] = args[key];
  for (const key of guarded.lists ?? []) if (Array.isArray(args?.[key])) named[key] = args[key].filter((item) => typeof item === "string");
  for (const key of guarded.patch ?? []) {
    if (typeof args?.[key] === "string") named[key] = args[key].split("\n").filter((line) => line.startsWith("***")).join("\n");
  }
  return named;
}

/**
 * What the helper is asked of a call, or null for one no guard could refuse: none names the global instruction, no
 * guardrail is on and, for a call `inside` the pane, neither its plan (`bounds`) nor the system opener is at stake. A
 * policy that is missing or does not read is asked about inside, where the helper records why, and starts nothing
 * outside.
 */
function guardQuestion(tool, input, inside, bounds) {
  const does = Object.keys(GUARDED).find((kind) => GUARDED[kind].tools.includes(tool));
  if (!does) return null;
  const guarded = GUARDED[does];
  if (guarded.actions && !guarded.actions.includes(input?.action)) return null;
  const bounded = () => (policyOn() ?? inside) || (inside && bounds(guarded.bound));
  if (does === "shell") {
    const command = input?.command;
    if (typeof command !== "string") return null;
    const opens = inside && OPENER_WORD.test(command) && VIEWABLE.test(command);
    return opens || namesGlobal(command) || bounded() ? { tool, command } : null;
  }
  const args = namedArgs(guarded, input);
  if (does === "code" && !args.code) return null;
  return namesGlobal(JSON.stringify(input ?? {})) || bounded() ? { tool, args } : null;
}

// omp's subagents run in the same process and get their own binding of this factory, sharing the module: the
// counts live here, and the main session's binding reports them. `asked` holds the tasks a `task` call asked for that
// no subagent has taken yet, oldest first.
// `planRecord` is where Hide keeps the pane's plan, once a prompt's answer said, and `plan` what was read there last.
const shared = (globalThis[Symbol.for("hide.extension")] ??= { children: new Map(), asked: [], publish: null, rootSession: null, rootNative: null, planRecord: null, plan: {} });

/**
 * Whether this process is a Hide Bot seat's agent (ADR 0068): it names no pane and carries the reference the core
 * handed the seat's process, by the rule the helper shares (`hide_agent_hooks::pane::in_seat`).
 */
function seat(env) {
  return !env.HIDE_PANE_ID && !env.CLAUDE_JOB_DIR && Boolean(env.HIDE_CAP_REF);
}

function managed(env) {
  // A pane Hide manages names itself HIDE_PANE_ID (`hide_agent_hooks::pane`, the rule the helper and the CLI share);
  // a Hide Bot seat's agent is answered as a pane's is.
  if (!env.HIDE_PANE_ID && !seat(env)) return false;
  // omp marks every shell it starts with OMPCODE=1 and Pi with PI_SESSION_ID: an agent started there is not
  // the pane's agent, and its prompts must not take the pane's letters.
  if (env.GJCCODE === "1" || env.CLAUDECODE === "1" || env.CODEX_THREAD_ID || env.OMPCODE === "1" || env.PI_SESSION_ID) return false;
  return helperPresent();
}

/** The helper's answer; a session that closed still confirms its letters and tells its counts. */
function helper(state, operation, input, budgetMs) {
  if (state.closed && operation !== "confirm" && operation !== "subagents") return Promise.resolve(null);
  return askHelper(state, AGENT, operation, input, budgetMs);
}

/** Whether `ctx` is one of omp's subagent sessions. */
function subagent(ctx) {
  return ctx?.agent?.kind === "sub";
}

/**
 * Whether `ctx` is the pane's own agent: the host's TUI, the one session drawn in the pane. Both hosts' RPC modes
 * report a UI too but draw nothing there, and another program in the pane may start one.
 */
function root(ctx) {
  // A seat's agent runs in its host's RPC or ACP mode, with no other program beside it to start one.
  return !subagent(ctx) && (ctx?.mode === "tui" || SEAT);
}

/**
 * The session file Herdr's integration reports for the pane, or null for an unsaved session. Absolute in either
 * system's spelling, as Herdr's own Pi integration judges it: Windows reports `C:\...`, which the host's `path` would
 * only call absolute on Windows.
 */
function sessionFile(ctx) {
  try {
    const file = ctx?.sessionManager?.getSessionFile?.();
    return typeof file === "string" && (path.posix.isAbsolute(file) || path.win32.isAbsolute(file)) ? file : null;
  } catch {
    return null;
  }
}

/** The host's own id for the session, which Memory and the pane's plan record know it by, or null. */
function nativeSession(ctx) {
  try {
    const id = ctx?.sessionManager?.getSessionId?.();
    return typeof id === "string" && id.length > 0 && id.length <= 4096 ? id : null;
  } catch {
    return null;
  }
}

/** Records `key` as the newest member of a Set of at most SESSION_LIMIT, dropping the oldest. */
function remember(set, key) {
  set.delete(key);
  if (set.size >= SESSION_LIMIT) set.delete(set.values().next().value);
  set.add(key);
}

/**
 * Sends the pane's subagent counts, with the running ones by id, oldest first, when they changed, or always when
 * `force`. One report runs at a time and only the newest waiting one follows it, so a burst of subagents costs two
 * helper runs, not one per change.
 */
function publishCounts(state, force) {
  const running = [];
  let done = 0;
  for (const [id, child] of shared.children) {
    if (child.busy) running.push({ id, kind: child.kind, task: child.task, started_unix_ms: child.started });
    else if (child.ran) done += 1;
  }
  running.sort((a, b) => (a.started_unix_ms ?? 0) - (b.started_unix_ms ?? 0));
  const working = running.length;
  // A subagent's task arrives with its first prompt, after its spawn counted it, so the key carries what each says.
  const key = `${working}/${done}/${JSON.stringify(running.map((child) => [child.id, child.kind, child.task]))}`;
  if (!force && key === state.published) return state.counting ?? Promise.resolve();
  // Only a report the core took counts as published: a failed one is sent again with the next change, prompt or rest.
  state.published = key;
  state.nextCount = { working, done, running, key };
  state.counting ??= (async () => {
    try {
      while (state.nextCount) {
        const next = state.nextCount;
        state.nextCount = null;
        const answer = await helper(state, "subagents", { working: next.working, done: next.done, running: next.running }, BUDGETS.report);
        if (answer?.reported !== true && state.published === next.key) state.published = null;
      }
    } finally {
      state.counting = null;
    }
  })();
  return state.counting;
}

/**
 * Sends the pane's own session's turn when what Hide was told last no longer says it: working, done, or idle after an
 * abort (PRD engine-bundle-1 D-10), and waiting for as long as a dialog stands over it. It carries the pane's counts.
 * One report runs at a time, after the session's start, and only the newest waiting one follows it.
 */
function tellTurn(state, ctx) {
  const session = sessionFile(ctx);
  const turn = state.dialog && !state.beside ? "waiting" : (state.turn ?? "idle");
  if (!session || (turn === state.told?.turn && session === state.told.session)) return;
  const failed = turn === "done" && state.failed ? { ...state.failed } : undefined;
  if (failed) state.failed.again = true;
  state.told = { session, turn, failed };
  state.nextTurn = state.told;
  state.turning ??= (async () => {
    try {
      await state.starting;
      while (state.nextTurn) {
        const next = state.nextTurn;
        state.nextTurn = null;
        let taken = false;
        // A report that was lost is made again: nothing after a dialog's opening or its close would name it.
        for (let tries = 0; !taken && tries < TURN_TRIES && !state.nextTurn; tries += 1) {
          const answer = await helper(state, "turn", { session_id: next.session, turn: next.turn, failed: next.failed, tells_cover: state.tellsCover }, BUDGETS.report);
          taken = answer?.reported === true;
          // A helper that took no part in it, such as a later build's, answers nothing however often it is asked.
          if (answer && answer.reported === undefined) break;
        }
        // A turn the core did not take is sent again with the next event that names it.
        if (!taken && state.told === next) state.told = null;
      }
    } finally {
      state.turning = null;
    }
  })();
}

/**
 * Whether Hide hears of everything that can cover the prompt while it stays on show, which it asks before it types a
 * letter's line there: Pi says when a dialog or panel opens and closes, and omp has none that does since 19.2.0. An
 * omp that names no version has not said so.
 */
function tellsCover(pi) {
  if (AGENT !== "omp") return true;
  const version = /^(\d+)\.(\d+)\.(\d+)/.exec(String(pi?.pi?.VERSION ?? ""));
  if (!version) return false;
  const at = OMP_COVERS.findIndex((part, index) => Number(version[index + 1]) !== part);
  return at < 0 || Number(version[at + 1]) > OMP_COVERS[at];
}

/** The pane's own turn moved. A run that starts under an open dialog works beside it, and rests under it again. */
function setTurn(state, ctx, turn) {
  state.turn = turn;
  state.beside = state.dialog && turn === "working";
  tellTurn(state, ctx);
}

/**
 * An extension's dialog or panel waits for the person (`ui_prompt_start`, `ui_prompt_end`, which Pi has and omp does
 * not). It takes the keys, and one drawn over the screen leaves the empty composer on show under it, so only this
 * event tells a letter's bell that the line would go into it. Its close brings back the turn as it is by then.
 */
function onDialog(state, ctx, open) {
  state.dialog = open;
  state.beside = false;
  tellTurn(state, ctx);
}

/** Whether the run `agent_end` closes was aborted: the host ends it with an assistant message that says so. */
function aborted(event) {
  const messages = Array.isArray(event?.messages) ? event.messages : [];
  return messages.at(-1)?.stopReason === "aborted";
}

/** `words` as a report carries them: a character cut in half would have Hide refuse the whole report. */
function cutWords(words) {
  return String(words ?? "").slice(0, FAILURE_LIMIT).replace(/[\ud800-\udbff]$/, "");
}

/** Why the run `agent_end` closes failed, in the words the host kept of it; null for one that did not. */
function failure(event) {
  const messages = Array.isArray(event?.messages) ? event.messages : [];
  const last = messages.at(-1);
  return last?.stopReason === "error" ? { message: cutWords(last.errorMessage) } : null;
}

/** One subagent's line: a spawn the parent dispatched, then its own session's turns. */
function child(id) {
  let entry = shared.children.get(id);
  if (entry) return entry;
  if (shared.children.size >= CHILD_LIMIT) {
    // A child still running is never forgotten: it would leave the working count while it works.
    const done = [...shared.children].find(([, line]) => !line.busy);
    if (!done) return null;
    shared.children.delete(done[0]);
  }
  entry = { busy: false, ran: false };
  shared.children.set(id, entry);
  return entry;
}

/**
 * Keeps each task an omp `task` call asks for: its words, how a row names it (its `description`, else its `name` in
 * words, `find_login_file` reads `find login file`, else its words) and the agent it asked for, the task's own or the
 * call's. No spawn names its task, and omp gives a generated id to a task the call did not name, in no fixed order.
 */
function noteAsked(event) {
  const input = event?.input;
  if (false || event?.toolName !== "task" || !Array.isArray(input?.tasks)) return;
  const words = (value) => (typeof value === "string" ? value.trim() : "");
  for (const task of input.tasks) {
    const text = words(task?.task);
    if (!text) continue;
    if (shared.asked.length >= ASKED_LIMIT) shared.asked.shift();
    const label = words(task.description) || words(task.name).replace(/[_-]+/g, " ").trim() || text;
    shared.asked.push({ text, label, kind: words(task.agent) || words(input.agent) });
  }
}

/**
 * A subagent's first prompt carries its task's words (omp 18.7.0: `Complete assignment thoroughly:` and the task), so
 * the oldest ask whose words it carries is its; the helper makes its label one short line.
 */
function takeAsked(id, prompt) {
  const entry = shared.children.get(id);
  if (!entry || entry.task || typeof prompt !== "string") return;
  const at = shared.asked.findIndex((asked) => prompt.includes(asked.text));
  if (at < 0) return;
  const [asked] = shared.asked.splice(at, 1);
  entry.task = asked.label;
  if (asked.kind && asked.kind !== "task") entry.kind ??= asked.kind;
  void shared.publish?.(false);
}

/**
 * A subagent runs or rests. `kind` is the agent definition a spawn named, kept unless it is omp's general `task`
 * agent, which says nothing a row could show.
 */
function setChild(id, busy, kind) {
  if (typeof id !== "string" || !id) return;
  const entry = child(id);
  if (!entry) return;
  entry.busy = busy;
  entry.ran ||= busy;
  if (busy) entry.started ??= Date.now();
  if (typeof kind === "string" && kind && kind !== "task") entry.kind ??= kind;
  void shared.publish?.(false);
}

async function onPrompt(state, event, ctx) {
  if (!root(ctx)) return undefined;
  const session = sessionFile(ctx);
  if (!session) return undefined;
  shared.rootSession = session;
  shared.rootNative = nativeSession(ctx);
  const deadline = Date.now() + BUDGETS.prompt;
  // Until the host writes a message that carried it, a session's prompts carry the start guidance, as Claude Code's
  // SessionStart does for a new or resumed session.
  const first = !state.guided.has(session);
  if (first) state.guidance ??= startGuidance(state, ctx);
  // Memory's session-start capsule is its own: it rides one written message per session, as Claude Code's SessionStart
  // capsule does, whether or not the guidance has arrived yet, and the prompt capsule follows it.
  const memoryFirst = !state.memoryStarted.has(session);
  const answer = await helper(
    state,
    "prompt",
    {
      session_id: session,
      native_session: nativeSession(ctx),
      prompt: clip(event?.prompt),
      cwd: ctx?.cwd,
      first,
      memory_first: memoryFirst,
    },
    Math.max(0, deadline - Date.now()),
  );
  if (answer !== null) shared.planRecord = answer.plan_record;
  const sections = [];
  let guided = false;
  if (first && answer !== null) {
    // Guidance still on its way is given to the next prompt instead.
    const guidance = await withBudget(state.guidance, deadline - Date.now());
    if (typeof guidance?.context === "string" && guidance.context) {
      sections.push(guidance.context);
      guided = true;
    }
  }
  if (typeof answer?.context === "string" && answer.context) sections.push(answer.context);
  if (sections.length === 0) return undefined;
  // omp can prepare one submission more than once and keeps only the attempt it delivers: each attempt carries its
  // own id, and only the one whose message the host writes is confirmed.
  const id = randomBytes(8).toString("hex");
  const letters = Array.isArray(answer?.letters) ? answer.letters.filter((letter) => typeof letter === "string") : [];
  const memoryStarted = memoryFirst && answer?.memory_start === true;
  holdPending(state, id, { session, letters, guided, memoryStarted });
  // Hidden: the host keeps it out of the conversation on screen and out of the title, and the reminder tags tell the
  // model it is not the operator's text. Hide writes those tags itself, so a letter cannot close them.
  const text = reminder(sections.join("\n\n"));
  return { message: { customType: CUSTOM_TYPE, content: text, display: false, details: { hide: id } } };
}

/** Forgets the writes and replies that never came; the letters they carried stay pending in Hide and come again. */
function forgetStale(state, now) {
  for (const [name, old] of state.pending) {
    if (now - old.at > PENDING_AGE_MS) state.pending.delete(name);
  }
  state.written = state.written.filter((entry) => now - entry.at <= PENDING_AGE_MS);
}

/** Makes room for `key`; a letter left out stays pending in Hide and reaches the next ask, and guidance left out comes again. */
function holdPending(state, key, entry) {
  const now = Date.now();
  forgetStale(state, now);
  if (state.pending.size >= PENDING_LIMIT) state.pending.delete(state.pending.keys().next().value);
  state.pending.set(key, { ...entry, at: now });
}

/** Whether letters this session handed over still wait for their receipt, the host's write or Hide's confirmation. */
function handoverOpen(state) {
  forgetStale(state, Date.now());
  if (state.confirming.size > 0) return true;
  for (const entry of [...state.pending.values(), ...state.written]) {
    if (entry.letters.length > 0) return true;
  }
  return false;
}

/**
 * The letters due while the pane's agent works, and those of the bell that opened its turn when the prompt had no time
 * for them, added to the tool's result so the agent reads them before its next
 * step (PRD letters-to-busy-agents D-02); confirmed as a prompt's letters are, once the host has written the result
 * with Hide's text still in it and then the reply that follows (`message_end` can still replace the result itself).
 * Only the pane's own agent asks, at the result of every tool call its model made (a `--now` letter goes at the next
 * one, D-05), except while letters it handed over still wait for their receipt: those are not added twice, and the
 * receipt comes with the reply, before the next result. A tool that calls other tools itself, as a script tool does,
 * brings their results here too: such a result goes to the script, not into the conversation, so it takes no letter,
 * and the script's own result does. The model's message says which calls are its own; the event's `parentToolCallId`
 * does not, since a program built on Pi may leave it off its script's calls (measured 2026-12-26).
 */
async function onToolResult(state, event, ctx) {
  if (!root(ctx) || !state.called.has(event?.toolCallId)) return undefined;
  const session = sessionFile(ctx);
  if (!session) return undefined;
  if (handoverOpen(state)) return undefined;
  const answer = await helper(state, "letters", { session_id: session, native_session: nativeSession(ctx) }, BUDGETS.letters);
  if (typeof answer?.context !== "string" || !answer.context) return undefined;
  const letters = Array.isArray(answer.letters) ? answer.letters.filter((letter) => typeof letter === "string") : [];
  // A letter Hide already took is never added twice.
  if (letters.some((letter) => state.confirmed.has(letter))) return undefined;
  const text = reminder(answer.context);
  if (letters.length > 0) holdPending(state, event.toolCallId, { session, letters, text });
  const content = [...(Array.isArray(event.content) ? event.content : []), { type: "text", text }];
  // Replacing the content alone drops a tool's structured result: it is returned with it.
  return event.structuredContent === undefined ? { content } : { content, structuredContent: event.structuredContent };
}

/** A message the host finished: Hide's hidden message is written, and the reply after it means the turn is recorded. */
function onMessageEnd(state, event, ctx) {
  if (!root(ctx)) return;
  const message = event?.message;
  if (message?.role === "custom" && message.customType === CUSTOM_TYPE) {
    const id = message.details?.hide;
    const pending = typeof id === "string" ? state.pending.get(id) : null;
    if (pending) {
      state.pending.delete(id);
      if (pending.guided) remember(state.guided, pending.session);
      if (pending.memoryStarted) remember(state.memoryStarted, pending.session);
      if (pending.letters.length > 0) state.written.push(pending);
    }
    return;
  }
  if (message?.role === "toolResult") {
    // The host finished the tool result carrying the letters; the reply after it proves it was kept and read. A
    // result a later handler replaced without Hide's text never reached the model: its letters stay pending in Hide
    // and ride the next ask.
    const id = message.toolCallId;
    const pending = typeof id === "string" ? state.pending.get(id) : null;
    if (pending) {
      state.pending.delete(id);
      if (kept(message.content, pending.text)) state.written.push(pending);
    }
    return;
  }
  if (message?.role !== "assistant") return;
  const parts = Array.isArray(message.content) ? message.content : [];
  state.called = new Set(parts.filter((part) => part?.type === "toolCall" && typeof part.id === "string").map((part) => part.id));
  if (state.written.length === 0) return;
  // The host wrote the prompt and Hide's message before the reply: only now are the letters received.
  const written = state.written;
  state.written = [];
  confirmWritten(state, written);
}

/** Whether a finished tool result's `content` still carries Hide's `text`. */
function kept(content, text) {
  return Array.isArray(content) && content.some((part) => part?.type === "text" && typeof part.text === "string" && part.text.includes(text));
}

/** Confirms the letters of the written messages once each; a letter Hide did not take rides the next ask again. */
function confirmWritten(state, written) {
  for (const { session, letters } of written) {
    const fresh = letters.filter((letter) => !state.confirmed.has(letter) && !state.confirming.has(letter));
    if (fresh.length === 0) continue;
    for (const letter of fresh) state.confirming.add(letter);
    // Only a confirmation Hide answered counts: a letter it did not take stays pending there, rides the next prompt
    // again and is confirmed then.
    void helper(state, "confirm", { session_id: session, letters: fresh }, BUDGETS.report).then((answer) => {
      const confirmed = Array.isArray(answer?.confirmed) ? answer.confirmed : [];
      for (const letter of fresh) {
        state.confirming.delete(letter);
        if (confirmed.includes(letter)) remember(state.confirmed, letter);
      }
    });
  }
}

async function onTool(state, event, ctx) {
  // Every such call comes here, and asks the helper only when a guard could refuse it.
  const bounds = (bound) => !SEAT && planBounds(shared.planRecord, shared.plan, bound);
  const question = guardQuestion(event?.toolName, event?.input, !state.guardOnly, bounds);
  if (!question) return null;
  const folder = "command" in question ? event.input.cwd : undefined;
  const request = { ...question, cwd: typeof folder === "string" && folder ? folder : ctx?.cwd };
  // A guard-only session asks for the guardrails alone, whatever pane its shell inherited.
  // The plan's record is the root session's, whichever of its subagents calls.
  const asker = state.guardOnly ? { guard_only: true } : { native_session: shared.rootNative };
  const answer = await helper(state, "tool", { ...request, ...asker }, BUDGETS.tool);
  if (typeof answer?.plan_record === "string") shared.planRecord = answer.plan_record;
  return typeof answer?.deny === "string" && answer.deny ? answer.deny : null;
}

/** The session guidance, read once; a read that failed is asked again by the next prompt that needs it. */
function startGuidance(state, ctx) {
  const reading = helper(state, "start", { cwd: ctx?.cwd }, BUDGETS.start).then((answer) => {
    if (answer === null && state.guidance === reading) state.guidance = null;
    return answer;
  });
  return reading;
}

function onSessionStart(state, ctx) {
  if (subagent(ctx)) {
    setChild(ctx.agent.id, true);
    return;
  }
  if (!root(ctx)) return;
  state.root = true;
  // What the conversation before ended with is nothing of this one's.
  if (shared.rootSession && sessionFile(ctx) !== shared.rootSession) Object.assign(state, { turn: null, failed: null });
  shared.rootSession = sessionFile(ctx);
  shared.rootNative = nativeSession(ctx);
  state.guidance ??= startGuidance(state, ctx);
  // The pane's session from its start, so letters and the inbox reach it before its first turn.
  if (shared.rootSession) {
    state.starting = helper(state, "session", { session_id: shared.rootSession, tells_cover: state.tellsCover }, BUDGETS.report);
    // A start clears the turn Hide keeps, so a dialog another extension opened as the session started is told after it.
    state.told = null;
    if (state.dialog) tellTurn(state, ctx);
  }
  if (true) {
    // A new session in the pane starts its counts at zero, as Claude Code's SessionStart does.
    shared.children.clear();
    shared.asked = [];
    shared.publish = (force) => publishCounts(state, force);
    void publishCounts(state, true);
  }
}

/** Runs `handler` so that nothing it throws or rejects with reaches the host. */
function quiet(handler) {
  return async (event, ctx) => {
    try {
      return await handler(event, ctx);
    } catch {
      return undefined;
    }
  };
}

function hide(pi) {
  if (typeof pi?.on !== "function") return;
  // Outside the pane's own agent Hide has no letters, counts or guidance for the session, but a guarded project's
  // protections hold there too (PRD agent-guardrails B22).
  if (!managed(process.env)) {
    if (helperPresent()) guardOnly(pi);
    return;
  }
  const state = {
    running: new Set(),
    lost: 0,
    closed: false,
    root: false,
    guidance: null,
    guided: new Set(),
    memoryStarted: new Set(),
    pending: new Map(),
    written: [],
    // The tool calls in the model's last message, whose results are messages of the conversation.
    called: new Set(),
    confirmed: new Set(),
    confirming: new Set(),
    published: null,
    counting: null,
    nextCount: null,
    // The session's own turn, whether a dialog stands over it or it runs beside one, and what Hide was last told.
    turn: null,
    dialog: false,
    beside: false,
    told: null,
    starting: null,
    tellsCover: tellsCover(pi),
    nextTurn: null,
    turning: null,
  };
  const on = (name, handler) => {
    try {
      pi.on(name, quiet(handler));
    } catch {}
  };
  on("session_start", (_event, ctx) => onSessionStart(state, ctx));
  // omp reports a session the operator switched to with its own event.
  on("session_switch", (_event, ctx) => onSessionStart(state, ctx));
  // `/fork` in the pane goes on in a session of its own.
  on("session_branch", (_event, ctx) => onSessionStart(state, ctx));
  on("session_context_clear", (_event, ctx) => onCleared(state, ctx));
  // Before the prompt's own handler looks for the letters and the guidance of the file the session is in.
  for (const name of ["before_agent_start", "message_end", "agent_end"]) on(name, (_event, ctx) => onMaybeMoved(state, ctx));
  // Past the budget the prompt goes on unchanged, and letters it would have carried stay pending in Hide.
  on("before_agent_start", async (event, ctx) => {
    if (subagent(ctx)) takeAsked(ctx.agent.id, event?.prompt);
    return (await withBudget(onPrompt(state, event, ctx), BUDGETS.prompt)) ?? undefined;
  });
  on("message_end", (event, ctx) => onMessageEnd(state, event, ctx));
  // Past the budget the result goes on unchanged, and the letters it would have carried stay pending in Hide.
  on("tool_result", async (event, ctx) => (await withBudget(onToolResult(state, event, ctx), BUDGETS.letters + 200)) ?? undefined);
  on("tool_call", async (event, ctx) => {
    noteAsked(event);
    let reason = null;
    try {
      reason = await onTool(state, event, ctx);
    } catch {}
    // A refusal is the one answer this extension blocks with: the host hands its reason to the model.
    return reason ? { block: true, reason } : undefined;
  });
  on("agent_start", (_event, ctx) => {
    if (subagent(ctx)) setChild(ctx.agent.id, true, ctx.agent.name);
    else if (root(ctx)) setTurn(state, ctx, "working");
  });
  on("agent_end", (event, ctx) => {
    if (subagent(ctx)) {
      setChild(ctx.agent.id, false);
      return;
    }
    if (!root(ctx)) return;
    // A turn whose reply never came leaves its letters pending in Hide for the next prompt.
    state.written = [];
    state.failed = failure(event);
    // An aborted run rests without being announced as finished. Pi may still retry, compact or take a queued
    // message after `agent_end`, so its turn ends at `agent_settled`; omp has no such event and ends it here.
    if (aborted(event)) setTurn(state, ctx, "idle");
    else if (true) setTurn(state, ctx, "done");
    // Each turn's end reports the counts again, as Claude Code's Stop does.
    if (true) void publishCounts(state, true);
  });
  on("agent_settled", (event, ctx) => {
    if (!root(ctx)) return;
    // A run the host aborted is no failure. Escape while Pi waits to try again only drops the retry, which it
    // settles with `aborted` false (1.12.0), so that turn ends with the failure it had.
    if (event?.aborted === true) state.failed = null;
    if (state.turn === "working") setTurn(state, ctx, event?.aborted === true ? "idle" : "done");
  });
  on("ui_prompt_start", (_event, ctx) => {
    if (root(ctx)) onDialog(state, ctx, true);
  });
  on("ui_prompt_end", (_event, ctx) => {
    if (root(ctx)) onDialog(state, ctx, false);
  });
  on("before_subagent_spawn", (event, ctx) => {
    if (!root(ctx)) return undefined;
    // The spawn's key is the subagent's id: it counts as working from dispatch.
    setChild(event?.spawnKey, true, event?.agent);
    return undefined;
  });
  on("session_shutdown", (_event, ctx) => {
    if (subagent(ctx)) {
      setChild(ctx.agent.id, false);
      return;
    }
    if (!state.root) return;
    state.closed = true;
    if (shared.publish && true) shared.publish = null;
    // A prompt or tool call still asking has no one to answer; a confirmation or a count finishes on its own budget.
    for (const running of state.running) {
      if (["prompt", "tool", "start"].includes(running.hideOperation)) {
        try {
          running.kill("SIGKILL");
        } catch {}
      }
    }
  });
}

/** The extension outside the pane's own agent: the guardrails' tool check and nothing else. */
function guardOnly(pi) {
  const state = { running: new Set(), lost: 0, closed: false, guardOnly: true };
  try {
    pi.on(
      "tool_call",
      quiet(async (event, ctx) => {
        let reason = null;
        try {
          reason = await onTool(state, event, ctx);
        } catch {}
        return reason ? { block: true, reason } : undefined;
      }),
    );
    pi.on(
      "session_shutdown",
      quiet(() => {
        state.closed = true;
        for (const running of state.running) {
          try {
            running.kill("SIGKILL");
          } catch {}
        }
      }),
    );
  } catch {}
}

/*
 * What Gajae-Code (gjc 0.24.1) does otherwise than Pi and omp, in this one place: its extension API has Pi's events,
 * and says who is asking in `ctx.sessionMetadata` and `ctx.hasUI` rather than in `ctx.agent` and `ctx.mode`. The
 * extension above reads a context in omp's words, which `omp` gives it.
 */
const omp = (ctx) => {
  if (!ctx) return ctx;
  const { kind, parentTaskPrefix, currentAgentType } = ctx.sessionMetadata ?? {};
  return {
    cwd: ctx.cwd,
    sessionManager: ctx.sessionManager,
    // Only gjc's own terminal screen has a UI: a print run has none, nor has a session its ACP mode hosts. Only gjc
    // says what kind a session is, so Pi or omp, pointed at gjc's folder, is no screen of gjc's and is only guarded.
    mode: kind === "main" && ctx.hasUI === true ? "tui" : "print",
    // A subagent's id is its place in the call and its task's id (`0-Alpha`).
    agent: kind === "sub" ? { kind, id: parentTaskPrefix, name: currentAgentType } : undefined,
  };
};

/**
 * A tool call as the calls in omp's words the guards are asked about: one, but for an `eval` whose cells are in
 * several languages, which is one for each. A `task` names its words `assignment` and itself by an `id`; `monitor`
 * runs a shell command and `bisect` one at each commit; `python` and each cell of `eval` run a text of code; `vim` is
 * an `edit` that names its file `file`, and `edit` keeps the name a patch moves a file to in the edit itself.
 * `generate_image` reads the pictures it starts from, all of them in one question.
 */
function ompCalls(event) {
  const input = event?.input ?? {};
  const as = (toolName, given) => ({ ...event, toolName, input: given });
  switch (event?.toolName) {
    case "task": {
      if (!Array.isArray(input.tasks)) break;
      const tasks = input.tasks.map((task) => ({ task: task?.assignment, description: task?.description, name: task?.id }));
      return [as("task", { ...input, tasks })];
    }
    case "monitor":
      return [as("bash", { command: input.command })];
    case "bisect":
      return [as("bash", { command: input.run })];
    case "python":
      return [as("eval", { language: "py", code: input.code })];
    case "eval":
      if (!Array.isArray(input.cells)) break;
      return inOneLanguage(input.cells).map(([language, code]) => as("eval", { language, code }));
    case "generate_image": {
      const named = (Array.isArray(input.input) ? input.input : []).map((image) => image?.path).filter((name) => typeof name === "string" && name);
      return named.length > 0 ? [as("bash", { command: `cat ${named.map(quoted).join(" ")}` })] : [];
    }
    case "vim":
    case "edit": {
      const list = (value) => (Array.isArray(value) ? value : []);
      const paths = [...list(input.paths), ...list(input.edits).map((edit) => edit?.rename)].filter((name) => typeof name === "string");
      return [as("edit", { ...input, path: input.path ?? input.file, ...(paths.length > 0 ? { paths } : {}) })];
    }
  }
  return [event];
}

/** The code of `cells` by its language, in the order each language first comes: a call may hold any number of cells. */
function inOneLanguage(cells) {
  const texts = new Map();
  for (const cell of cells) {
    if (typeof cell?.code !== "string") continue;
    texts.set(cell.language, [...(texts.get(cell.language) ?? []), cell.code]);
  }
  return [...texts].map(([language, codes]) => [language, codes.join("\n")]);
}

/** `text` as one word of a POSIX shell, which gjc's `bash` runs on every system. */
const quoted = (text) => `'${text.replaceAll("'", `'\\''`)}'`;

/** Whether a run's end is a stop on the way: gjc makes room in the context and goes on with the same run. */
function goesOn(event) {
  return event?.stopReason === "maintenance" && ["pruned", "compacted", "promoted"].includes(event.maintenanceOutcome);
}

/**
 * `/clear` keeps the session and empties what the model knows: the guidance and Memory's index are given again with
 * the next prompt. A move made at rest just before it is told first, or the next prompt would find it and bring back
 * what the clear forgot.
 */
function onCleared(state, ctx) {
  onMaybeMoved(state, ctx);
  const session = sessionFile(ctx);
  state.guided.delete(session);
  state.memoryStarted.delete(session);
  state.guidance = null;
}

/**
 * A session moved to another folder (`move_session`, `/move`) goes on in a file of another folder, which no event
 * says: the next prompt, message or rest does. It is the same conversation only while its own id is; another id is
 * another conversation, which its own event tells.
 */
function onMaybeMoved(state, ctx) {
  const session = root(ctx) ? sessionFile(ctx) : null;
  if (!session || session === shared.rootSession || nativeSession(ctx) !== shared.rootNative) return;
  for (const given of [state.guided, state.memoryStarted]) {
    if (given.delete(shared.rootSession)) remember(given, session);
  }
  shared.rootSession = session;
  state.starting = helper(state, "session", { session_id: session, tells_cover: state.tellsCover }, BUDGETS.report);
  state.told = null;
  if (state.turn) tellTurn(state, ctx);
}

export default function gjc(pi) {
  if (typeof pi?.on !== "function") return;
  hide({
    pi: pi.pi,
    on(name, handler) {
      const told = (event, ctx) => handler(event, omp(ctx));
      if (name === "tool_call") {
        pi.on(name, async (event, ctx) => {
          // Asked together, so a call waits for one question's time however many it is.
          const answers = await Promise.all(ompCalls(event).map((call) => told(call, ctx)));
          return answers.find((refused) => refused);
        });
        return;
      }
      if (name !== "agent_end") {
        pi.on(name, told);
        return;
      }
      pi.on(name, (event, ctx) => (goesOn(event) ? undefined : told(event, ctx)));
      // A run that failed before it could end says so in an event of its own.
      pi.on("agent_failed", told);
    },
  });
}
