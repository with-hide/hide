/* global __dirname, clearInterval, setInterval, setTimeout */
// A stand-in ACP seat. Only Desk can give its process the authority to run
// these CLI calls as the thread. No credential leaves this process.
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const readline = require("node:readline");

const { cli, repo } = require("./fixture.json");

function hide(...args) {
  const result = spawnSync(cli, args, { encoding: "utf8", timeout: 60_000 });
  try {
    return JSON.parse(result.stdout.trim().split("\n").at(-1));
  } catch {
    throw new Error(`hide ${args[0]} ${args[1]} failed: ${result.error?.code ?? result.signal ?? result.status}`);
  }
}

function exercise(step) {
  const created = hide("mission", "create", "--title", step);
  if (!created.ok) return { created };
  const notes = { key: "notes", title: "Notes", kind: "general", criteria: ["Report saved"] };
  const change = { key: "fix", title: "Fix", kind: "change", delivery: "direct", criteria: ["Fixed"] };
  const plan = (node, extra = {}) => hide("mission", "plan", "--inline", JSON.stringify({ nodes: [node], ...extra }));
  if (step === "scoped") {
    const nested = plan({ ...change, repos: ["nested"] });
    const code = plan({ ...change, repos: ["selected"] }, { repos: { selected: { path: repo } } });
    return { created, nested, code };
  }
  const code = plan(change);
  if (step === "mentioned" || step === "default") return { created, code };
  const wait = plan({ key: "wait", title: "Wait", kind: "wait", wait: { pr: 7 } });
  const destination = plan(notes, { destination: "main" });
  const general = plan(notes);
  const started = hide("mission", "start");
  const worker = hide("agent", "spawn", "--parent", "here", "--kind", "claude", "--name", "notes",
    "--intent", created.value.mission.id + ":notes", "--brief", "Save your report in notes/.");
  return { created, code, wait, destination, general, started, worker };
}

const send = (message) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n");

/** What a spec has the next message do in place of a plain reply (`nextTurn` in bot-seat.ts), once; none for a plain one. */
function nextTurn() {
  const file = path.join(__dirname, "next-turn.json");
  if (!fs.existsSync(file)) return null;
  const turn = JSON.parse(fs.readFileSync(file, "utf8"));
  fs.unlinkSync(file);
  return turn;
}

/** The turn under way: its prompt's id and session, until it ends. */
let turn = null;
const end = (words, stopReason = "end_turn") => {
  if (!turn) return;
  const { id, sessionId } = turn;
  turn = null;
  if (words) send({ method: "session/update", params: { sessionId, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: words } } } });
  send({ id, result: { stopReason } });
};

readline.createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params, result } = JSON.parse(line);
  // The answer to the card this turn put up: the option pressed, said back as the agent was handed it.
  if (method === undefined) return end(result?.outcome?.optionId ? "Pressed " + result.outcome.optionId : "", result?.outcome?.optionId ? "end_turn" : "cancelled");
  if (method === "initialize") return send({ id, result: { protocolVersion: 1, agentCapabilities: {} } });
  if (method === "session/new") return send({ id, result: { sessionId: "seat-" + process.pid } });
  if (method === "session/cancel") return end("", "cancelled");
  if (method === "session/prompt") {
    turn = { id, sessionId: params.sessionId };
    const text = params.prompt.map((part) => part.text).join(" ");
    // What the agent was handed, for a spec that checks what reached it beside what the thread draws.
    fs.writeFileSync(path.join(__dirname, "last-prompt.txt"), text);
    const step = [...text.matchAll(/exercise (folder|scoped|mentioned|default)/g)].at(-1)?.[1];
    if (step) {
      const out = path.join(__dirname, step + ".json");
      let answer;
      try {
        answer = exercise(step);
      } catch (error) {
        answer = { failure: error.message };
      }
      fs.writeFileSync(out + ".tmp", JSON.stringify(answer));
      fs.renameSync(out + ".tmp", out);
    }
    const next = nextTurn();
    if (next?.run) {
      return send({ id: "card-" + id, method: "session/request_permission", params: { sessionId: params.sessionId,
        toolCall: { toolCallId: "card-" + id, title: next.run, kind: "execute", rawInput: { command: next.run } }, options: next.options } });
    }
    if (next?.ask) {
      // An agent reports the command it asks with.
      const call = { toolCallId: "ask-" + id, title: "hide thread ask", kind: "execute", status: "completed" };
      send({ method: "session/update", params: { sessionId: params.sessionId, update: { sessionUpdate: "tool_call", ...call } } });
      const asked = spawnSync(cli, ["thread", "ask", next.ask, ...next.choices.flatMap((choice) => ["--option", choice])], { encoding: "utf8", timeout: 60_000 });
      if (asked.status !== 0) return end("ask failed: " + asked.stderr);
    }
    // An agent told nothing else ends its turn there; one with more to say writes on once its question is out.
    if (next?.ask) return next.only ? end("") : void setTimeout(() => end("Done"), 1500);
    if (next?.hide) {
      const refused = next.hide.map((args) => spawnSync(cli, args, { encoding: "utf8", timeout: 60_000 })).find((run) => run.status !== 0);
      return end(refused ? "refused: " + refused.stderr : next.says);
    }
    if (next?.fails) {
      turn = null;
      return send({ id, error: { code: -32603, message: next.fails, ...(next.data ? { data: next.data } : {}) } });
    }
    // A connector that hides its agent's failure: the turn ends as done with nothing in it.
    if (next?.nothing) return end("");
    // A reply half said, and the rest once the spec lets it on (`goOn` in bot-seat.ts).
    if (next?.half) {
      send({ method: "session/update", params: { sessionId: params.sessionId, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: next.half } } } });
      const on = path.join(__dirname, "go-on");
      const wait = setInterval(() => {
        if (!fs.existsSync(on)) return;
        clearInterval(wait);
        fs.unlinkSync(on);
        end(next.rest);
      }, 50);
      return undefined;
    }
    // Work that goes on until the seat is stopped.
    if (next?.goesOn) return undefined;
    // Its process ends under the turn once the spec says so, as one killed does: the connection closes with no answer.
    if (next?.dies) {
      const gone = path.join(__dirname, "die");
      return void setInterval(() => {
        if (!fs.existsSync(gone)) return;
        fs.unlinkSync(gone);
        process.kill(process.pid, "SIGKILL");
      }, 50);
    }
    return end("Done");
  }
  if (id !== undefined) send({ id, result: {} });
});
