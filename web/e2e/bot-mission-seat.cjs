/* global __dirname */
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
readline.createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (method === "initialize") return send({ id, result: { protocolVersion: 1, agentCapabilities: {} } });
  if (method === "session/new") return send({ id, result: { sessionId: "seat-" + process.pid } });
  if (method === "session/prompt") {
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
    send({ method: "session/update", params: { sessionId: params.sessionId, update: {
      sessionUpdate: "agent_message_chunk", content: { type: "text", text: "Done" },
    } } });
    return send({ id, result: { stopReason: "end_turn" } });
  }
  if (id !== undefined) send({ id, result: {} });
});
