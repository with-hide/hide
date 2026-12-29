# Gajae-Code 0.24.1 samples

`session.jsonl` is the synthetic conversation every agent's contract sample holds, in the records gjc 0.24.1 writes.
The other files are sessions a real gjc 0.24.1 wrote on macOS on 2026-12-29, in a home of its own and against a scripted stand-in model, read by `tests/it/gjc.rs`; the expected values there are what these records say, read by eye.

| File | What was played |
| --- | --- |
| `subagents.jsonl` | a `task` call that started two subagents in the background, and the one `async-result` message that handed over both ends |
| `cleared.jsonl` | `/clear`, a prompt with a hidden message of the extension's beside it, then `/fork`, whose file this is |
| `renamed.jsonl` | `/new`, `/rename` three times, `/thinking high` (no command of gjc's, so a prompt) and `/model` |
| `question.jsonl` | one question of the `ask` tool, answered |
| `aborted.jsonl` | a turn stopped with Esc |

What was changed: the checkout is `/work/app` (a test puts its own folder there), the home is `/home/u`, and gjc's `workflow-intent-diff` and `service_tier_change` records and the scored tool list of a `search_tool_bm25` result are left out.
The shared task and the one-word reply (`tests/fixtures/thread/gjc-0.24.1/`, `tests/fixtures/thread/reply/gjc-0.24.1/`) were made the same way.
