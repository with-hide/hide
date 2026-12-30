# Background end samples

Each folder holds real session records of one agent in which background work ended, read by `tests/it/background_end.rs`.
The test's expected values are what these records say, read by eye, never the reader's output.

Every sample is cut from a real record and redacted the same way:

- The checkout is `/work/app` (the test puts its own folder there) and the home is `/home/u`.
- Operator words, commands and the agent's words that named private work are replaced with plain stand-ins of the same shape.
- Ids, times, exit codes, statuses and the record's own fields are left as written.
- Records that hold no conversation and nothing about background work (hook runs, notices) may be dropped, and a long tool output cut short.

| Folder | Agent and version | Where it came from | What ends in it |
| --- | --- | --- | --- |
| `claude-2.1.332` | Claude Code 2.1.332 | five records of the operator's sessions, joined into one session | a command that failed while the agent worked, one a new process found stopped, a subagent, a monitor, a command that ended while the agent rested |
| `claude-2.1.312` | Claude Code 2.1.312, the version the Hide Bot adapter pins | a headless run made for this sample on 2026-12-30 | a command, a monitor and a subagent that waited on its own command, each stopped by the agent with `TaskStop`, whose results alone say so; a stop refused |
| `claude-2.1.358` | Claude Code 2.1.358 | the same run | the same, the subagent stopped at work, which a notification says too |
| `codex-0.172.0` | Codex CLI 0.172.0, a paginated rollout | two turns of one rollout and the end of another | a command that failed after its turn ended, one that ended well, one that ended inside its turn (not background work) |
| `antigravity-cli` | Antigravity CLI, transcripts of 2026-10-16 and 2026-11-28 | two conversations | a background command that finished, one the agent killed |
| `grok-1.0.92` | Grok 1.0.92 | two headless runs made for this sample in a home of their own | two background commands (one failing), a subagent the agent did not wait on, a command the agent killed, a subagent it waited on (not background work) |
| `omp-18.7.0` | omp 18.7.0 | a headless run made for this sample | two commands run as background jobs (one failing) and a subagent job, delivered in one message |
