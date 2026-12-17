// A stand-in agent that speaks ACP over its standard streams, as the program an agent definition file's
// `[acp] run` names does: it opens a session, lists one command of its own and says back what follows
// `say back:` in a prompt. It needs no sign-in and asks no model.
const readline = require("node:readline");

const send = (message) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n");
const update = (sessionId, update) => send({ method: "session/update", params: { sessionId, update } });
readline.createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (method === "initialize") return send({ id, result: { protocolVersion: 1, agentCapabilities: {} } });
  if (method === "session/new") {
    const sessionId = "echo-" + process.pid;
    send({ id, result: { sessionId } });
    return update(sessionId, { sessionUpdate: "available_commands_update", availableCommands: [{ name: "echo", description: "Say the words back" }] });
  }
  if (method === "session/prompt") {
    const text = params.prompt.map((part) => part.text ?? "").join(" ");
    const said = /say back: ([^\n]*)/.exec(text)?.[1] ?? "nothing to say back";
    update(params.sessionId, { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "You said: " + said } });
    return send({ id, result: { stopReason: "end_turn" } });
  }
  if (id !== undefined) send({ id, result: {} });
});
