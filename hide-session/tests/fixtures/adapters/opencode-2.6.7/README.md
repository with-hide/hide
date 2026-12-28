# OpenCode samples

Rows of `opencode.db` that a real OpenCode wrote on macOS on 2026-12-28, in a home of its own, in a sandbox that reaches this machine's addresses alone, against a stand-in model provider; read by `tests/it/opencode.rs` and by the unit tests of `src/opencode.rs`.
The conversations are invented, and a test's expected values are what these rows say, read by eye.

| File | Written by | What was played |
| --- | --- | --- |
| `opencode.sql` | 2.6.7 | a question answered in words, a file written, read, edited and counted by a command, a question tool answered, a subagent, a tool the model asked for and OpenCode 2 has not, a command the operator refused; then a fork of it with a prompt, a compaction that failed, one that did not, and a prompt after it |
| `asking.sql` | 2.6.7 | a question tool still waiting for its answer |
| `turns.sql` | 2.6.7 | a command that prints a pull request's address, a command left running that ends with code 3, and a prompt that was undone, whose messages OpenCode took away, before another |
| `moved.sql` | 1.19.6, then 2.6.7 | the scenes of `opencode.sql` and its fork in OpenCode 1, moved into its own tables by OpenCode 2 as it first opened the file, and one conversation of 2.6.7 beside them |
| `../opencode-2.1.0/opencode.sql` | 2.1.0 | a file read, a command and an answer, in the oldest version Hide supports, which has no `session_part` table |

The task every agent's sample holds and the one-word reply are beside the other agents' (`tests/fixtures/thread/opencode-2.6.7/`, `tests/fixtures/thread/reply/opencode-2.6.7/`), made the same way.

What was changed in the rows:

- Only the tables a reader reads and the one their keys name are kept, with OpenCode's own `CREATE` statements and the indexes of `session_message`; OpenCode 1's own tables are left out of `moved.sql`.
- The checkout is `/work/app` (the test puts its own folder there) and the home `/home/u`.
- What `cat /etc/shells` printed is cut to two lines.
- `asking.sql` is one session cut from a database that holds others.
- Ids, times, places, statuses and every other field are left as written.
