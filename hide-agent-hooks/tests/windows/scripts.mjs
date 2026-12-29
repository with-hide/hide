// Hide's Pi, omp and Gajae-Code extension as this build writes it, loaded on Windows the way each host loads it and run against
// the real helper, so the path the file names, the spawn with no shell, stdin and stdout all cross Windows as they will
// on an operator's machine.
//
// `tests/it/windows_scripts.rs` writes the file and runs this once per agent with HIDE_SCRIPT and HIDE_SCRIPT_AGENT
// set; it prints one JSON line for the test to read: the texts the script added to its session's prompts, and the
// tool result it answered while the session worked, which asks the helper for the letters due and goes on unchanged
// when the ask brings none.

import { readFileSync } from "node:fs";
import { win32 } from "node:path";
import { pathToFileURL } from "node:url";

const AGENT = process.env.HIDE_SCRIPT_AGENT;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const fixture = (path) => JSON.parse(readFileSync(new URL(`../fixtures/${path}`, import.meta.url), "utf8"));
// A slow runner can miss a prompt's budget, and the script then gives the guidance to a later prompt.
const PROMPTS = 3;

Object.assign(process.env, { HIDE_PANE_ID: "w1:p1" });
const module = await import(pathToFileURL(process.env.HIDE_SCRIPT).href);

async function extension() {
  const samples = fixture(`pi-extension/${{ pi: "pi-1.0.4.json", omp: "omp-18.7.0.json", gjc: "gjc-0.24.1.json" }[AGENT]}`).samples;
  const sample = (name) => structuredClone(samples[name]);
  // Both hosts name a session file by a Windows path here, `C:\...`, not the fixture's POSIX one.
  const sessionFile = win32.join(process.cwd(), ".pi", "agent", "sessions", "fixture", "session.jsonl");
  if (!win32.isAbsolute(sessionFile) || sessionFile.startsWith("/")) throw new Error(`not a Windows session file: ${sessionFile}`);
  const context = (name) => {
    const facts = sample(name).ctx;
    return {
      hasUI: true,
      mode: "tui",
      cwd: process.cwd(),
      sessionManager: { getSessionFile: () => sessionFile, getSessionId: () => facts.sessionId },
    };
  };
  const handlers = new Map();
  module.default({
    on(name, handler) {
      handlers.set(name, [...(handlers.get(name) ?? []), handler]);
      return () => {};
    },
  });
  const emit = async (name, event, ctx) => {
    let result;
    for (const handler of handlers.get(name) ?? []) result = await handler(event, ctx);
    return result;
  };
  await emit("session_start", sample("session_start").event, context("session_start"));
  const added = [];
  for (let attempt = 0; attempt < PROMPTS; attempt += 1) {
    const result = await emit("before_agent_start", sample("before_agent_start").event, context("before_agent_start"));
    if (typeof result?.message?.content === "string") added.push(result.message.content);
    await sleep(1000);
  }
  const tool = { ...sample("tool_result.bash").event, content: [{ type: "text", text: "RESULT" }] };
  // The model's message that makes the call, which the host finishes first: only such a call's result asks for letters.
  const calling = { type: "message_end", message: { role: "assistant", content: [{ type: "toolCall", id: tool.toolCallId, name: "bash", arguments: {} }] } };
  await emit("message_end", calling, context("message_end.assistant"));
  const result = await emit("tool_result", tool, context("tool_result.bash"));
  await emit("session_shutdown", { type: "session_shutdown" }, context("message_end.assistant"));
  // The extension answers nothing for a result it leaves as it is.
  return { prompts: added, tool_result: result === undefined ? tool.content[0].text : JSON.stringify(result) };
}

const answered = await extension();
// A helper call the script gave up on may still be closing; the answer is complete without it.
process.stdout.write(`${JSON.stringify(answered)}\n`, () => process.exit(0));
