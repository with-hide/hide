# A turn's end in a conversation

- Code: `web/src/components/conversation/turn-end-line.tsx`, `web/src/components/conversation/rows.ts`, `web/src/components/desk/desk-turns.ts`, `web/src/components/conversation/session-end-line.tsx`, `hide-session/src/thread/build.rs`, `hided/src/mobile/conversation.rs`, `hide-core/src/runtime/desk.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Rule

A turn cut short stands in the session's conversation as one gray divider, its caption first and the rule after it (`TurnEndLine` on `RuleLine`, operator decision 2026-12-06): `중단됨 · 1초 일함` for the operator's stop, `차례 끊김 · 오류 · 4분 일함` or `차례 끊김 · 사용 한도 · …` for a refusal.
The reason stands in the warning colour, and the time runs from the turn's message to the end, shown only where the records say both.
It stands in no one's message, as the compaction's divider does, beside Desk, in a pane's conversation mode, in a Hide Bot thread and on the phone, which all draw it through the same part and the same row rule (`conversationRows`).
It opens nothing: the turn's steps fold into its one line above it, which opens them (`TrailLine`, [the work trail](session-thread/thread.md)), or into its one run's line, so no two lines open the same calls.

Its words are a session's end's (`useEndParts` in `session-end-line.tsx`), so the delegated session's end line and node (`SessionEndLine`, `RailEnd`) say `중단됨` for the same stop, and `차례 끊김 · 오류` or `· 사용 한도` for the same refusal.

The session reader turns each record of a cut into one `tool_call_update` of its own, `turn_end:<record>`, marked `_meta.hide.turn_end.reason` in the core's words for a session's end (`interrupted`, `error`, `limit`, `hide_core::model::SessionEnd`) and `at_ms` with when the record says the turn ended (`Thread::turn_cut`):

| Agent | Stop (`interrupted`) | Refusal (`error`; `limit` where the record names it) |
| --- | --- | --- |
| Claude Code | a `user` record `[Request interrupted by user]` or `… for tool use]` | a synthetic reply marked `isApiErrorMessage`, `limit` when its `error` is `rate_limit` |
| Codex | `event_msg` `turn_aborted` with `reason` `interrupted` | `event_msg` `task_complete` carrying an `error`, `limit` when its `codex_error_info` is `usage_limit_exceeded` |
| Pi | a reply with `stopReason` `aborted`; Pi 1.0.4 writes an Esc during a tool call as `error`, drawn as recorded | a reply with `stopReason` `error`; no limit kind |
| omp | a reply whose `errorId` has the UserInterrupt flag; its own silent abort (SilentAbort) and any other abort draw no line | a reply with `stopReason` `error`, `limit` when its `errorId` has the UsageLimit flag |
| Grok | `turn_completed` with `stop_reason` `cancelled`, at its `_meta.agentTimestampMs` | `turn_completed` with `stop_reason` `rate_limit` (`limit`) or carrying an `error`, the error never caused here |
| Antigravity | a response step with `status` `CANCELED`, with no time | a response step with `status` `ERROR`, with no time; no limit kind; seen only retried, so a failure it gave up on may draw no line |
| Hermes | a reply whose `finish_reason` is `interrupted` | a reply whose `display_kind` is `failed_turn`, `limit` when its `error_surface` has the `billing` layer or the code `rate_limit` or `free_plan_limit` |
| OpenCode | a turn whose end says `interrupted` | a turn whose end says `failed`, `limit` when its error is `provider.quota` or `provider.rate-limit`; a rate it is still trying again draws nothing |
| Gajae-Code | a reply with `stopReason` `aborted` | a reply with `stopReason` `error`; no limit kind |

The agent's own words about the stop (Codex's `<turn_aborted>` note, the line Claude Code shows for a refusal) are never a second line, and one stop written twice in a row is read once.
The operator's stop always stands, since no agent tries a stopped turn again, and an older computer's or device's stop, sent as the agent's words marked `interrupted`, reads as the same line.
An error or a limit the agent went straight on after, or that a newer end follows directly, was retried (Pi and agy write an error and then try again), so it draws nothing; where background work ended between them woke the agent to new work, and the end before it stands.
A wake that draws no line (Claude Code's quota resume, a watched command's event) cannot be told from a retry, so the end before it is dropped, a gap [INSTALL.md](../INSTALL.md#what-each-system-supports) names.
While the session still works, an error or a limit at the end of its running turn waits, since it may be being retried, and stands once the session rests.
An agent that records nothing of a stop gets no line, never a guess, and one that records no limit kind reads its limit as `오류`; [INSTALL.md: What each system supports](../INSTALL.md#what-each-system-supports) holds those gaps.

A phone whose `open` says it draws the line (`turn_end`) is sent the mark as it is (`call_meta`); an older phone that reads the thread is sent the stop as the `interrupted` words it drew and no refusal, which it never drew, and one that reads words alone the stop as its `stopped` message (`Form::of`, `redact`).
A turn's end also ends what the phone lists as still running, as a new message does (`hided/src/mobile/calls.rs`).

A Hide Bot thread's stopped reply ends in the same line from the end the core writes on it (`end`: `interrupted` for the operator's stop, `exited` for a process that ended under it, read `종료됨`, and `worked_ms` from the turn's message, else its start, to the end, `finish_turn`), on the desktop with the turn's calls to unfold (`deskRows`, `web/src/components/desk/desk-turns.ts`) and on the phone (`BotThread.tsx`) with nothing to unfold.
A turn stopped with ■ before the agent did anything but think leaves no line when its message goes back to the box ([the box](desk/box.md)); when the message stays (an automation's, a connection's), it leaves a reply holding only its end, so the line stands under that message and a stopped turn never reads as a slow one; the thread's row neither counts nor reads that reply, a connection's wait goes on, and the next agent is not told it (`DeskItem::holds_only_its_end`, with-hide/hide#3820).
A reply a size cap cut, one whose failed turn its notice says once, and one kept before the core wrote an end draw no line, never a guessed time.

## Why

The operator asked that a stopped turn read as another app's `Interrupted after 1s ›` does (2026-12-06): until then a stop was a tiny `중단됨` with no time, Codex 0.174's stop drew nothing at all (its note moved to a `developer` message), and an error or a usage limit left the conversation silent.
The agents' records were measured on their installed versions the same day, by stopping each and making each fail, and Grok and Antigravity, which this guide's hooks table had listed as reporting no stop, do record one.

## Check

`hide-session/tests/it/thread.rs` (`each_agents_record_of_a_turn_cut_short_is_one_end_line_with_its_kind`, from each agent's real record shape, omp's silent abort included), `hide-session/tests/it/hermes.rs` (Hermes's, from its database), `web/src/components/desk/thread-panel.test.tsx` (the line, its unfolding, the retried error), `web/src/components/conversation/rows.test.ts` (the older mark, a wake after an end, a working session's error), `web/src/components/desk/desk-turns.test.ts` and `hide-core/src/runtime/desk.rs` (`a_stopped_reply_records_why_it_ended_and_how_long_it_worked`), and `hided/src/mobile/conversation.rs` (`a_turns_cut_reaches_a_phone_as_its_mark_alone`, each phone form).
