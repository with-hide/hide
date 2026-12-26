# Hermes Agent 1.1.1 samples

Rows of `state.db` (schema version 35) that a real Hermes Agent 1.1.1 (build `canary.20261224T205128Z-v1.1.1`, commit `4f19896848`) wrote on macOS on 2026-12-26, in a home of its own and against a stand-in model provider, read by `tests/it/hermes.rs` and by the unit tests of `src/hermes.rs`.
The conversation is invented, and the test's expected values are what these rows say, read by eye.

| File | What was played |
| --- | --- |
| `state.sql` | a delegation to a subagent, a command the operator refused, a question asked twice (first in a shape the tool refuses), a command left running, a message typed while the agent worked; then `/branch`, `/undo`, `/compress` and `/title` in the branched conversation; then `/new`, a command whose end Hermes reports, and an interrupted turn |
| `switched-and-failed.sql` | a reply, `/model` to another model, a reply, a turn the provider refused |

The task every agent's sample holds and the one-word reply are beside the other agents' (`tests/fixtures/thread/hermes-1.1.1/`, `tests/fixtures/thread/reply/hermes-1.1.1/`), made the same way.

What was changed in the rows:

- Only the three tables a reader reads, the one their keys name (empty) and the version are kept, with Hermes's own `CREATE TABLE`, and of a row only the columns that say something of the conversation.
- The checkout is `/work/app` (the test puts its own folder there), Hermes's folder is `/home/u/.hermes`, and the provider's address `http://127.0.0.1/v1`.
- Of `model_config` only the marks that tell a session's parent and a subagent's effort are kept; of a compaction's summary and a tool's long hints only the beginning.
- One message sent while the provider was gone, the session's last, is cut.
- Ids, times, statuses and every other field are left as written.
