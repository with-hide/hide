# One-word reply samples

Each folder holds one agent's session of the same scene, named as that agent's task sample is (the agent, then its version), which is how the test finds it, read by `tests/it/thread.rs` for the model and the effort its reply ran with ([ADR 0026, What a reply ran with](../../../../../docs/adr/0026-session-threads.md#what-a-reply-ran-with)).
The scene: an empty folder, the agent started by Hide with no model or effort chosen, and one prompt, `OK라고만 답해. 도구는 사용하지 마.`, answered `OK`.
Each folder's `expected.json` is the model and the effort its reply ran with, and whether a record named each before the reply, as these records say, read by eye, never the reader's output; `every_agents_reply_names_the_model_and_the_effort_it_ran_with` reads it.

Every sample is cut from a real record and redacted the same way:

- The checkout is `/work/app` (the test puts its own folder there), and the session's id is the one the same agent's task sample uses, so the test lays both out alike.
- Only the scene's own records are kept: the session's header, the records that name the model or the effort, the prompt and the reply; what the harness, a hook or Hide put in the session (instructions, guidance, settings notes, hook runs) is dropped.
- Ids, times, model names, efforts, usage and the record's own fields are left as written.

| Folder | Agent and version | Where it came from |
| --- | --- | --- |
| `claude-2.1.340` | Claude Code 2.1.340 | the scene, run on 2026-12-09 |
| `codex-0.174.0` | Codex CLI 0.174.0, a paginated rollout | the scene, run on 2026-12-09 |
| `grok-1.0.106` | Grok 1.0.106, `updates.jsonl` and `summary.json` | the scene, run on 2026-12-09 |
| `antigravity-1.5.27` | Antigravity CLI 1.5.27 | the scene, run on 2026-12-09 |
| `hermes-1.1.1` | Hermes Agent 1.1.1, rows of `state.db` | the scene, run on 2026-12-26 against a stand-in model provider (`../../adapters/hermes-1.1.1/README.md`) |
| `opencode-2.6.7` | OpenCode 2.6.7, rows of `opencode.db` | the scene, run on 2026-12-28 against a stand-in model provider (`../../adapters/opencode-2.6.7/README.md`), with the effort `high` chosen: with none chosen its records say `default` |
| `pi-1.0.4` | Pi 1.0.4 | one finished turn of a session of 2026-11-26, its prompt and reply replaced by the scene's: the scene on 2026-12-09 failed sign-in (401), which writes the chosen model on a failed reply and proves nothing |
| `omp-18.7.0` | omp 18.7.0 | one finished turn of a session of 2026-11-26, as Pi's: the scene on 2026-12-09 failed its provider's key check (400) |
| `gjc-0.24.1` | Gajae-Code 0.24.1 | the scene, run on 2026-12-29 against a scripted stand-in model (`../../adapters/gjc-0.24.1/README.md`), with the effort `high` chosen: with none chosen its records say `inherit`, which names no level |
