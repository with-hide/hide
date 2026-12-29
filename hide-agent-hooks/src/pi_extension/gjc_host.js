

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