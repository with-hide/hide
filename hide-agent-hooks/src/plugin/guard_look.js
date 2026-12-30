// The guard's own look at a tool call before the helper is started for it, one text in every script of Hide's that is
// JavaScript (`src/plugin/guard_look.js`), so nearly every call starts no program.

// The project guardrails' policy, which Hide's core writes for this machine: its place, and the keys any of which is a
// protection (`hide_agent_hooks::guardrails`). It is read again only when the file changes, so a machine with no
// protection on starts no helper for a file tool (PRD agent-guardrails B27).
const PROTECTIONS = __HIDE_POLICY__;
const POLICY = path.join(homedir(), ...PROTECTIONS.path);
const policy = {};
// A call naming the Hide global instruction always asks the helper, which refuses its write whatever the guardrails
// say (PRD memory-self-improve D-07); the name is matched as the helper's guard matches it.
const GLOBAL_INSTRUCTION = __HIDE_GLOBAL_INSTRUCTION__;
// The state folders the helper's guard knows: the one Hide installed this file for, `HIDE_STATE_DIR`,
// `$XDG_STATE_HOME/hide` and `~/.hide/state`.
const STATE_DIRS = __HIDE_STATE_DIRS__;
// The tools the guards judge, by what each does, and the arguments that say to what: the guards' own list
// (`guardrails::payload::script_tools`). The rest of a write (its content) is not sent.
const GUARDED = __HIDE_GUARDED__;
// Whether a shell command can hand a result to the system opener: a word of an opener and a target Hide's View shows,
// the helper's own byte test (`opener_guard::may_hold_opening`), whose reading of the call decides.
const OPENERS = __HIDE_OPENERS__;
const OPENER_WORD = new RegExp([...OPENERS.words, "(?:^|[^a-z0-9])ii(?![a-z0-9])"].join("|"), "i");
const VIEWABLE = new RegExp(`${OPENERS.schemes.join("|")}|\\.(?:${OPENERS.extensions.join("|")})(?![a-z0-9])`, "i");

__HIDE_NAMES_GLOBAL__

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
