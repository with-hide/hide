// Runs an extension of an earlier Hide as Pi or omp keeps running it after an update, with the events those hosts send,
// and prints what the host was given (`tests/it/kept_open.rs` reads it).
import { writeFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";

const [script, , letter] = process.argv.slice(2);
const handlers = new Map();
const { default: extension } = await import(pathToFileURL(script).href);
extension({ pi: { VERSION: "19.4.11" }, on: (name, handler) => handlers.set(name, handler) });

const session = path.resolve("one.jsonl");
const ctx = { hasUI: true, mode: "tui", cwd: process.cwd(), sessionManager: { getSessionFile: () => session, getSessionId: () => "one" } };
const emit = (name, event = {}) => handlers.get(name)?.({ type: name, ...event }, ctx);
const wrote = (message) => emit("message_end", { message });
const call = (toolName, input) => emit("tool_call", { toolName, toolCallId: "call_1", input });

await emit("session_start", { reason: "startup" });
const prompt = await emit("before_agent_start", { prompt: "Fix it", systemPrompt: "" });
await emit("agent_start");
await wrote({ role: "user" });
await wrote({ role: "custom", ...prompt?.message });
await wrote({ role: "assistant", content: [{ type: "toolCall", id: "call_1" }] });
const guarded = await call("read", { path: ".env" });
const opened = await call("bash", { command: "open report.html" });
const free = await call("read", { path: "README.md" });
const written = await call("write", { path: ".env", content: "KEY=2" });
// omp hands an edit of several files its list alone.
const several = await call("edit", { input: "", paths: ["a.txt", "b.txt"] });
await emit("before_subagent_spawn", { spawnKey: "One", agent: "explore" });
// Another letter comes while the agent works.
writeFileSync(letter, "letter-2");
const finished = { toolName: "read", toolCallId: "call_1", input: {}, content: [{ type: "text", text: "read" }] };
let result = null;
// A result that comes before the prompt's letters are confirmed takes none, and a later one does.
for (const until = Date.now() + 60000; !result && handlers.has("tool_result") && Date.now() < until; await sleep(20)) {
  result = await emit("tool_result", finished);
}
await wrote({ role: "toolResult", toolCallId: "call_1", content: result?.content ?? [] });
await wrote({ role: "assistant", content: [] });
await emit("agent_end", { messages: [] });
await emit("agent_settled");
const given = (blocked) => blocked?.reason ?? null;
console.log(JSON.stringify({ guarded: given(guarded), opened: given(opened), free: given(free), written: given(written), several: given(several), work: result?.content?.at(-1)?.text ?? null, prompt: prompt?.message?.content ?? null }));
