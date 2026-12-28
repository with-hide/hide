// One turn of a conversation through Hide's two halves with the real helper, on every system: that the path they name,
// the start with no shell, its input and its output cross it (`tests/it/opencode_plugin.rs` reads what this prints).

import { OpenCode, PROJECT, policy } from "./host.mjs";

const done = [];
const host = await OpenCode.start({ after: (cleanup) => done.push(cleanup) }, 30000);
policy(true);
host.create("ses_a");
await host.terminal("w1:p1", "ses_a");
const prompt = await host.prompt("ses_a");
host.run("ses_a");
const written = await host.call("ses_a", "write", { path: ".env", content: "KEY=1" });
const free = await host.call("ses_a", "write", { path: "README.md", content: "# app" }, "call_2");
const removed = await host.call("ses_a", "opencode_worktree_remove", { directory: PROJECT }, "call_3");
const [, letter] = await host.result("ses_a", "call_2");
// What the terminal tells is told off the turn's own time: the test says when it heard that the turn runs, and ends this
// program once it heard its end.
process.stdin.once("data", () => host.rest("ses_a"));
process.stdout.write(`${JSON.stringify({ prompt, written, free, removed, letter: letter ?? null })}\n`);
process.stdin.on("close", () => {
  for (const cleanup of done) cleanup();
  process.exit(0);
});
process.stdin.resume();
