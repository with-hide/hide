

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
    // Only gjc's own terminal screen has a UI: a print run has none, nor has a session its ACP mode hosts.
    mode: ctx.hasUI === true ? "tui" : "print",
    // A subagent's id is its place in the call and its task's id (`0-Alpha`).
    agent: kind === "sub" ? { kind, id: parentTaskPrefix, name: currentAgentType } : undefined,
  };
};

/**
 * A tool call as the calls in omp's words the guards are asked about: one, but for an `eval` of several cells. A
 * `task` names its words `assignment` and itself by an `id`; `monitor` runs a shell command and `bisect` one at each
 * commit; `python` and each cell of `eval` run a text of code; `vim` is an `edit` that names its file `file`, and the name a patch moves a file to in the edit itself.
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
      return input.cells.map((cell) => as("eval", { language: cell?.language, code: cell?.code }));
    case "vim":
    case "edit": {
      const list = (value) => (Array.isArray(value) ? value : []);
      const paths = [...list(input.paths), ...list(input.edits).map((edit) => edit?.rename)].filter((name) => typeof name === "string");
      return [as("edit", { ...input, path: input.path ?? input.file, ...(paths.length > 0 ? { paths } : {}) })];
    }
  }
  return [event];
}

/** Whether a run's end is a stop on the way: gjc makes room in the context and goes on with the same run. */
function goesOn(event) {
  return event?.stopReason === "maintenance" && ["pruned", "compacted", "promoted"].includes(event.maintenanceOutcome);
}

/**
 * `/clear` keeps the session and empties what the model knows: the guidance and Memory's index are given again with
 * the next prompt.
 */
function onCleared(state, ctx) {
  const session = sessionFile(ctx);
  state.guided.delete(session);
  state.memoryStarted.delete(session);
  state.guidance = null;
}

/**
 * A session moved to another folder (`move_session`, `/move`) goes on in a file of another folder, which no event
 * says: the first message or rest after it does.
 */
function onMaybeMoved(state, ctx) {
  const session = root(ctx) ? sessionFile(ctx) : null;
  if (!session || session === shared.rootSession) return;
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
          for (const call of ompCalls(event)) {
            const refused = await told(call, ctx);
            if (refused) return refused;
          }
          return undefined;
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
