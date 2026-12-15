# The bell line, the composer and the menu read as a stop

- Code: `hide-session/src/bell_line.rs`, `hide-core/src/delivery/bell.rs`, `hide-core/src/delivery/composer.rs`, `hide-agent-adapter/src/composer.rs`, `hide-core/src/runtime/leftover.rs`, `hide-core/src/operator_input.rs`, `hide-core/src/composer_checks.rs`, `hide-core/src/runtime/unreadable_letters.rs`, `hide-agent-adapter/agents/codex.toml`
- Index: [delivery.md](../delivery.md)

## The bell line

The doorbell submits one line through the engine's prompt operation: `🦉 <writer> <kind>: <the letter's first line>`, followed by how many more letters wait for the same recipient when there are any, and ` · hide inbox` for a Codex or Grok recipient (the adapter's `bell_names_inbox` declaration):

```
🦉 label-end-fix report: label end fix opened PR #881
🦉 hierarchy-pen-scratch 보고: Pen 시안이 준비됐습니다 · 외 1통
```

A pane shows the line, and the rows the agent wraps it onto, as blue-grey words on a pale band ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#the-doorbells-lines-in-a-terminal)).
How the agent echoes it is the adapter's declaration: the glyph its composer begins with (`composer.marker`) comes before the owl, and `BellEcho::chrome` names the marks its own output rows begin with, which end a wrapped line.
Every agent whose `bell` types the line declares a `bell_echo` and no other does, which `hide-agent-adapter`'s contract test holds, so a new bell target that has not said how it echoes the line fails there rather than showing a bright letter; the web shell reads the projection in `contracts/agent-adapters.json`.

The kind and the count are worded in the operator's interface language, the one Hide AI writes in (`Runtime::interface_language`: the language chosen in Settings, else this machine's primary language read once at launch, else English), which the doorbell reads with the recipient's connector under the runtime's lock from state the runtime holds, with no I/O.

| Kind | en | ko | zh-CN | ja |
| --- | --- | --- | --- | --- |
| request | request | 요청 | 请求 | 依頼 |
| block | blocked | 막힘 | 受阻 | ブロック |
| report | report | 보고 | 报告 | 報告 |
| progress | progress | 진행 | 进展 | 進捗 |
| reply | reply | 답장 | 回复 | 返信 |
| watch warning | watch | 감시 | 监视 | 監視 |
| N more waiting | ` · and N more` | ` · 외 N통` | ` · 另有 N 封` | ` · ほか N 通` |

A kind this build does not know reads as a letter (letter, 편지, 信, 手紙).
Nothing reads the words back: a letter's turn is recognized by the whole line its ledger kept when it rang ([Recognizing the bell](#recognizing-the-bell)), so a change of language between the ring and the turn changes nothing.
The writer is the name the sender registered under (`hide agent register`, `hide agent spawn --name`), except a Hide identity that writes for someone, which its own name names as its envelope does, `hide:thread:<n>` for a Hide Bot thread and `hide:access:<tool>` for an external tool (so the agent can answer it, and a session's conversation reads a thread's letter as that thread's bot's, operator 2026-12-04, where the runtime's name was `hide` for both), else the title Hide's screens give it while its pane still hosts that session, else its runtime's name, such as Codex; never a pane id and never its registration id, which belong to the letter's envelope ([Names](identities-and-views.md#names-on-the-wire-and-on-screen)).
The line is for a person, so nothing compares it: when the doorbell types it, it records for the label beside the line the writer's wire name and the letter's kind (`labels::input::Letter`), which the judged message keeps, and that wire name is what a child's lineage names its parent by ([status-model.md: A question still waiting](../status-model.md#a-question-still-waiting)).
A watch warning is named by the agent it watches, and its first line says for how long nothing moved, that the agent stopped with a question, or that it is blocked at a prompt ([Watch activity and completion](notices-persistence-watch.md#watch-activity-and-completion)).
Both are looked up in memory when the bell rings, on the doorbell's thread, never on the session-sync thread.
The first line is the body's first line that has anything to show, cut to 60 characters with `…`, and the writer is cut to 32; a body with no such line leaves the colon and summary out.
Agents learn from their session guidance that this first line is the letter's one-line summary, and that a prompt beginning with `🦉` brings a letter that `hide inbox` shows if the prompt did not.
The mark is U+1F989 without a variation selector; Codex CLI on Windows may show the line without the owl.
The line's parts (the mark, each language's kind words and waiting-letter phrase, the inbox tail and the name and summary limits) are named once in `hide-session/src/bell_line.rs`, which the bell writes from and whose transcript readers tell the line from the operator's own words by its whole shape (`is_bell_line`), so Project Memory and a session's link facts never take a letter's wake for the operator's request (`docs/project-sessions-and-memory.md` in with-hide/hide-private).

Whether the line names `hide inbox` is decided per runtime (`bell::names_inbox`), by whether its bell turn can arrive without Hide's hooks having run in the pane.
Claude Code runs every user-level hook it is given, so its prompt hook hands the turn the letter and its session guidance has already said what `🦉` means; its line ends at the summary.
Codex runs a user-level hook only once its own trust review approved that exact entry, so another tool's change to `hooks.json` silently stops Hide's, and a Codex attached to its shared app-server daemon runs hooks in the daemon's environment rather than the pane's ([agent-hooks.md](../agent-hooks.md)); its bell turn can then arrive with neither the letter nor the guidance, so its line ends with ` · hide inbox`.
Grok's prompt hook observes the submission without adding letter context, so its line names `hide inbox` too; tool or turn-end intake still confirms the letters.

The line is submitted to the checked pane through the engine's prompt operation (`prompt_agent`) on every system, so the engine owns how each agent's input reader finishes a paste and submits it: the text goes in as one paste when the program has turned bracketed paste on, then Enter follows 300 ms later (`PROMPT_SUBMIT_DELAY`).
Hide adds no cursor keys or submission delay of its own.
A manually started agent is eligible once the engine detects it; it needs no start of its own, and the engine refuses a blocked or still-starting one (`agent_blocked`, `agent_not_ready`) before it writes anything.
On macOS, Herdr 0.9.5 accepted `/help` from Claude Code 2.1.302 and Codex CLI 0.163.0 through six launch paths each: direct binary, the journey's exec launcher, a shell alias, a shell function, `npx --no-install --call`, and managed `agent.start`.
The manually started agents were accepted with `unknown` status and no readiness report once detected; npx calls before detection returned `agent_not_found` and both were accepted after detection.
This measured prompt admission for those two CLIs on macOS under Herdr, not letter intake or other agents and systems.
The request asks for no turn wait and allows five seconds for the engine's ordered PTY writes to finish, outside the runtime lock; success is only a bell attempt, and the prompt hook still has to confirm intake.
The existing draft, identity and readiness checks, three-attempt limit and retry policy remain in force, and arbitrary phone replies retain their own submission contract.
The line carries nothing a composer acts on while it is typed.
Control characters become spaces, characters that draw nothing or reorder text are dropped (`display_text::one_line`), and runs of whitespace become one space.
`@` opens the file picker in Claude Code and Codex and `$` opens Codex's skill picker, and Enter would accept the picker's choice instead of submitting, so both are typed as their full-width forms `＠` and `＄`; a backslash before Enter continues the line in Claude Code, so `\` is typed as `＼`.
The sender and the summary carry no character above U+FFFF and no `·`: Codex CLI on Windows drops the former as it receives the line, so they are left out before the spaces are folded and its transcript holds the typed line less only the owl, and `·` is typed as `∙`, so the line's own ` · ` only ever opens the waiting-letter or inbox tail; a sender with nothing left to show is written as `…`.
This makes the line's shape unambiguous for the transcript readers (`hide-session/src/bell_line.rs`) rather than leaving them to guess; a line an earlier build typed can still carry either, and one whose summary was only an emoji or began with `· ` may read as the operator's.
`/`, `!` and `#` act only as a prompt's first character, and the line begins with `🦉`.

## Recognizing the bell

The reservation that spends one of a letter's three bells saves the exact line on the letter (`bell_line`) before it is typed.
A prompt hook's pull is the bell's exactly when its digest is that of the saved line of a `pending` letter whose recipient is the caller's own pane and native session (`mailbox::rang`).
The core and hook share `hide_agent_hooks::delivery::prompt_digest`: a prompt is first read as the words typed and pasted, in order (`hide_session::pasted::typed_text`, the wrapper Claude Code records, [Input an agent did not take](input-ladder.md#input-an-agent-did-not-take)), then every line break (CR, LF, U+2028 and U+2029) and every character above U+FFFF is removed, a tab is read as four spaces, Unicode `White_Space` is trimmed from its ends, and its SHA-256 is compared exactly, with no agent or system branch.
The core reads the three texts it compares by that one rule: the prompt a hook reports, a person's message in a session file, and the text Hide typed.
The agent journey's own bell check (`scripts/agent_journey/cells.py`, `bell_turn`) applies the line-break, U+FFFF and trim steps and not the paste reading, because a bell is one line far below the size Claude Code wraps.
Line breaks identify nothing: a terminal paste sends each as CR, an agent records LF, and Grok on Windows takes a pasted brief without them (the fake-model agent journey, 2026-11-01), while a bell is one line.
Codex CLI 0.163.0's Windows input reader can drop non-BMP characters, so losing the owl or another such character leaves the bell recognizable; every BMP character, including U+FE0F, remains significant.
Older hooks' whole-line digests remain accepted against the saved line, including an existing `🔔` reservation, without migrating the ledger.
Remove whole-line compatibility only when no hook older than this build can still run and no pending letter keeps a `🔔` reservation: a letter waits until its agent takes it or ends, so a saved line goes with its letter and needs no ledger migration.
New hooks send only the canonical digest.
A new hook paired with an older daemon that has not been restarted may fail to match the canonical digest and repeat the bell until the daemon runs the new build.
A person who types `🦉` and the same words before the doorbell saved them, a bell line copied into another agent's pane, and a line whose letter was already taken in or cancelled are therefore ordinary prompts.
Once the line is saved, submitting it in that pane takes the letter whoever pressed Enter: the prompt then names the letter it brings.
A second bell for the same letter saves its own line, so a hook of the first one that arrives after it is an ordinary prompt too.
The ledger refuses a saved line longer than 512 bytes or holding a control character.

## Reading the composer

Hide routes every key to a pane but cannot see the composer, so any key not followed by a submission holds the bell as a draft.
Counting keys cannot tell a draft from an erased one: Claude Code folds a paste into `[Pasted text #1 +11 lines]`, and one Backspace removes it whole.
So the screen decides, and only when it says the composer is empty.

When the doorbell's verdict for a pending letter, for the operator's answer to a mission's decision, or for the ring of a status cell ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)), is `draft` and input is quiet (the engine reports it `idle`, `done` or `working` and current, with no key and no change of status for the 30-second quiet period), the doorbell asks the engine once for the pane's visible screen with its styling (`Engine::read_screen`).
The read runs on the doorbell's own thread, off `Mutex<Runtime>` and never on the session-sync thread, once per observed draft, state generation and pane size (the grid the pane's view last reported, `Runtime::delivery_pane_size`), again on the bell's backoff only while the screen shows no composer (below), and counts against the doorbell's eight engine calls a pass; a cut screen is a failed read.
The screen is judged by the agent's composer declaration (below).
Only a positive `empty` releases the draft, as [Deliver now](intake.md#delivering-a-held-letter-now) does: the input up to the read is no draft (`released_input_at_unix_ms`), the composer mark goes, and the doorbell's next pass rings with every guard it always applies.
A key, even with the same timestamp, a session change or a change of status or state sequence between the read and the release keeps the hold (`composer.release_refused`).
A working pane uses the same positive-empty decision as a resting pane; version calibration still runs only after a known-empty turn has ended.
`not_empty`, a failed or timed-out read, an agent with no declaration and a version not checked keep today's hold, with the waiting mark after two minutes.
`not_found` is not a draft: the screen was read and shows no composer where the declaration puts it, because the pane is too narrow for the agent to draw one (Claude Code's rule needs 8 columns) or a menu or a dialog covers it.
The letters are held for that (`composer_unreadable`), and the screen is read again on the bell's backoff, 5 seconds doubling to two minutes, since it can change with nothing Hide observes: the agent redraws only once a resize reaches it, and a menu can close on its own.
A key, a change of state or a new size of the pane is a new episode, read once it is quiet, so a pane widened with no key and no state change is read at once, and again on the backoff when that read still saw the narrow frame, and rings once its composer reads empty; a pane that stays too narrow costs one read every two minutes.
On 2026-11-27 a Conductor's pane stood 6 columns wide all night beside the desk, and its one `not_found` read held two reports for 7 hours as a draft no one saw (mission-108).
Each read is logged as `composer.read` with the pane, agent, version, verdict, the size it was read at and, for a screen not read empty, the parser step that stopped it (`reason`, below), and each draft not read as `composer.not_read` with its reason (`kind_undeclared`, `version_unknown`, `version_unchecked`, `version_unconfirmed`) once per draft; no record carries screen text.

Each agent's adapter declares where its composer sits and what an empty one shows (`hide_agent_adapter::composer`, the `composer` field of each row in `declarations.rs`), and one parser judges every agent.
Empty is a positive signature only: nothing at all, or the agent's known placeholder in its known style; never "anything faint", since Grok draws a paste in grey.
A screen with no composer where the declaration puts it is `not_found`.
A screen not read empty names the step that stopped it (`composer::Miss`): `no_rule` or `no_top_rule` (no rule, or none above the bottom one), `no_region` (no box or marked line), `no_marker`, `open_under` (the rows under the composer are not the ones the agent draws there at rest, each beginning with its declared words, which only an agent that declares them is read for: a list, a picker, a question or a notice is open under it and may take the keys), `placeholder_style` (a placeholder's text in another style, which for Claude Code is any text not dim) or `not_placeholder` (text that is no placeholder).

| Agent | Composer | Empty |
| --- | --- | --- |
| Claude Code | the `❯` line and any lines under it, between the last `─` rule and the rule above it, which may carry the session's name | nothing, or only text in the dim attribute (SGR 2): its start hint `Try "…"` and the next prompt it suggests after a turn, whose words change; typed text, what is left of a word partly erased, its paste mark and a suggestion Tab took are plain |
| Codex | the `›` line and its indented lines down to a blank line | only the dim `Ask Codex to do anything`, or under 27 columns, where Codex cuts it at the pane's edge (`Ask Codex to do`, `Ask Codex to do anyth`), a start of it with every character dim; the same words typed are in the default pen and hold text |
| Grok | the `❯` line inside the last `╭`/`╰` box, between its `│` borders; `>` for `❯` on a console Grok takes for Windows' legacy one, as a pane on Windows is | nothing, or only italic text (SGR 3): the next prompt it predicts after a turn, whose words change; typed text and the grey `[Pasted: …]` chip are never italic |
| Pi | the lines between the last two `─` rules | the rules adjacent |
| omp | the `╰─` line | nothing, or the `⇧⇥ to change thinking effort` hint; the next prompt omp 19 predicts after a turn holds text, since omp draws it in its theme's `dim` colour, which a theme may give typed text too; a paste shows `📄 #1` |
| Antigravity | the `>` line between the last two `─` rules, with only its status line beginning `? for shortcuts` under the bottom rule | nothing after the marker, or only text in palette grey (colour 8): the mode hint shift+tab cycles, whose words change with the mode; typed text and the paste mark are drawn in the default colour |

The doorbell, the input guard and `hide pane read` ([pane commands](pane-commands.md)) share one parser that reads the composer's region and classifies each line by the agent's declaration.
A marked suggestion counts as empty when the guard checks for the exact draft that Hide tried to type.
A placeholder that is the agent's guess at the next prompt (`suggests`, Claude Code's dim text or Grok's italic ghost text) reads as the agent's suggestion and a fixed hint (Codex, omp, Antigravity) as nothing.
omp's composer declares `unmarked_suggestion` because its prediction has no pen of its own, so text it holds has no author its screen can tell; only a forced input asks the core's input record instead ([Forced letters](intake.md#forced-letters)).

A paste of many lines that an agent keeps as one mark is declared with the mark's words and how it counts the lines (`Composer::pasted`, `PasteMark`), so a brief Hide typed is read as still in the composer when the composer shows that mark alone with the brief's count: Claude Code `[Pasted text #1 +11 lines]` for twelve lines (it counts line breaks), Antigravity `[Pasted text #1 +12 lines]`, Pi `[paste #1 +12 lines]` and Grok `[Pasted: 12 lines]` (they count lines), from the same captures.
Codex shows a paste as its text, and omp's `📄 #1` carries no count that ties it to the text, so neither declares one.

The declarations were measured on 2026-10-21 under Herdr 0.9.5 at 60 columns (Claude Code 2.1.306, Codex 0.163.0, Grok 1.0.62, Pi 1.0.4, omp 18.7.0, Antigravity 1.4.4): type `hello 안녕하세요`, Backspace it all, paste 12 lines, Backspace twice, clear; `hide-agent-adapter/tests/it/composer.rs` judges those captures.
A rule above the composer may carry a label: Claude Code 2.1.314 draws a session's own name, given with `claude --name` or `/rename`, in its top rule as `──── name ─`, drops the run of `─` before a name too long for the pane (` long na… ─`), and after `/color` draws the `─` in that colour and the name in black on it; the engine's and Hide's agent names do not reach it, nor does the title Claude Code makes up for a session.
So a top rule is either a line of `─` alone or a label between a space and a closing run of `─`, every `─` of it drawn in the bottom rule's own colour (a palette or 24-bit one), which typed text never is; what lies between the rules is judged as before.
Measured on 2026-10-30 under Herdr 0.9.5 at 60 columns, the six steps above and the empty composer after a turn, for a named and an unnamed session, plus the coloured and cut names (`claude-2.1.314-*` captures); agy 1.4.11 draws nothing in its rule after `/rename`, and Pi 1.0.4 writes in its top rule only while it works or when a draft overflows (`↑ 3 more`), never over an empty composer at rest.
Claude Code 2.1.332's next prompt suggested after a turn was captured on 2026-11-29 in a private 80-column terminal with a Hide pane's `TERM` and `COLORTERM` (`claude-2.1.332-suggest-*`): put through `prompt.suggest`, the path its own guesses take, since Claude Code stops guessing for an account that left 20 in a row unused; its source names it the suggestion shown dim in the empty composer for Tab to take.
It reads empty, so it neither holds a letter nor refuses `--force` (with-hide/hide#3144); a suggestion Tab took is the operator's text.
Grok's predicted next prompt and its Windows marker were measured on 2026-10-22 with Grok 1.0.52, the pinned version, after a turn ended (the earlier captures had none), on its own and with `GROK_FORCE_LEGACY_CONSOLE=1`, the console a Windows pane gets; its source draws the suggestion with `ghost_text_style`, dim and italic, on every system.
omp 19.2.1's predicted next prompt was captured on 2026-11-28 in the agent journey's 80-column pane on Linux after a turn ended (`omp-19.2.1-predicted`); omp draws it with its theme's `dim` style, a colour and no SGR attribute, and typed text in the theme's `text` colour, which a theme may set to the same value, so no style tells a prediction from a draft and an omp composer showing one reads as holding text.
omp 19.4.11, captured on 2026-12-14 in a private 80-column terminal against the fake model, drew it in (141,148,163) and typed text in (229,229,231), put the cursor before it as before a draft whose start the cursor was moved to, and drew it again once an erased draft left the composer empty; a character typed or a line pasted over it replaced it, and Enter submitted that text alone (2026-12-15, the same terminal).
An ordinary letter to omp never reads its composer, since omp is not rung and the letter rides its next prompt or tool call (the daily real-login run of 2026-12-14 passed `letter` with predictions on); while a prediction shows, `hide letter send --force`, and a mission answer sent with `지금 보내기`, is typed over it only while nothing reached the pane since a prompt hook of omp's own session took the composer, and refused `composer_not_empty` after a key, a `hide pane send` or Hide's own typing there, or with no such hook since the core started, as after a restart; a forced letter read again before its typing follows the same rule and otherwise goes back to waiting as an ordinary one, and `hide pane send` waits only after a person typed since the last submission (operator decision 2026-12-15, with-hide/hide#3967, narrowing the 2026-11-28 one).
The journey turns omp's predictions off in both its routes (`composer.predictions`, `OMP_SET_UP` in `scripts/agent_journey/local.py`), so its composer cell reads drafts only.
Agy 1.5.11's mode hints and the lists it draws under its composer were captured on 2026-11-19 in an isolated Hide at 80 columns (`agy-1.5.11-*` captures).
Every declaration also reads at the pane floor, the 18 columns Hide never draws, sizes or splits a terminal pane under ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#the-pane-floor), `composer::PANE_FLOOR_COLUMNS`): measured on 2026-11-27 with Claude Code 2.1.332, Codex 0.172.0, Grok 1.0.92, Pi 1.0.4, omp 18.7.0 and Antigravity 1.5.18 in a private 18-column, 40-row terminal with a Hide pane's `TERM` and `COLORTERM`, the composer at rest and with `hello 안녕하세요` typed (`*-18-columns-*` captures), plus Codex's cut placeholder at 24 and 26 columns and `Ask Codex to do` typed by hand at 18.
A declaration reads a placeholder the agent cuts at the pane's edge only where it says so (`Placeholder::cut`, Codex's alone), and only when every character is in the placeholder's own style, so typed words, even the placeholder's, and typed words followed by a dim rest of it hold text.
Claude Code, Codex, Grok and Antigravity are rung, so only their drafts are released; the other declarations serve the agent journey's `composer` cell and a bell target added later.
Antigravity's declaration also clears the composer of an agy fork's pane before Hide types `/fork` there ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md), Antigravity's Fork): it is read for any agy version, since a screen it cannot confirm empty is typed into as before and logged as `fork.composer_unconfirmed`, so a declaration that no longer matches agy never stops a fork.
[INSTALL.md](../INSTALL.md#what-each-system-supports) records what has not been measured (the light theme, Windows and Linux).

### Catching an agent's screen change

An agent update can move or restyle its composer under the declaration, so a release is allowed only for an agent version whose declaration was seen to work.
Hide knows a version from the hook diagnosis of the machine the pane is on, which reads the installed runtime's `--version` there (`hide_agent_hooks::runtime_compatibility`).
The core's own machine's is refreshed with the kit.
A device's helper answers the same `HookDiagnosis` call from its own account and its own program search, the same on macOS, Linux and Windows, and the device's coordinator asks it as soon as the device is connected and again a minute after each answer (`kit::DeviceDiagnosisReader`, a worker thread outside the runtime lock, never gated on a window being attached, since letters are delivered without one).
The core keeps the last answer for each registered device (`Runtime::ingest_device_hook_diagnosis`) and drops it with the device, so a pane on a device is read by the version its own machine has installed, never by the core's or another device's; a read the device cannot answer keeps the last one.
An agent with no hook runtime, a device not read yet, or a program that answers no version has no version Hide knows, and its drafts hold as before (`version_unknown`).
A version's check is kept for the agent and version and not for the machine, so a device whose Claude Code is a version that already passed on another machine reads by that check; the composer is read again right before every bell on any version (`clear_to_type`), so a screen that draws differently on one system holds the letter there rather than ringing over it (with-hide/hide-private#654).
That read holds a screen with no composer on it as `composer_unreadable` and one it could not read or judge as `composer_unconfirmed`, each tried again on the bell's backoff of 5 seconds doubling to two minutes, and at once when the pane's size changes, since a resized pane draws its screen anew; a `composer_unreadable` bell holds every letter waiting behind it for the same recipient, since the one bell names them all, also while it sits out its backoff; a `hide letter send --force` or `hide pane send` the read refuses still names both `composer_unconfirmed`.
At a moment a pane's composer is known empty (a turn that a prompt hook of the pane's own session started has ended, and no key came since), the doorbell reads the screen of a version not yet passed and judges it, once per pane and moment and at most one pane every five seconds.
Hide's own typing counts against that moment as a key does: a bell, a mission answer, a brief typed again or its Enter, and a 마무리 맡기기's words stand in the composer until the agent takes them, so the pane records when Hide last typed there (`Runtime::note_hide_typing`, under the lock before the typing) and a hook moment before it is no known-empty one.
Typing into a pane that has had no prompt hook yet is not recorded, since every hook moment there comes after it: a spawn's brief, a task start's first prompt, and agy's `/fork` with the composer clearing before it in the fork's new pane.
The next one is the end of the turn the typed input's own prompt hook starts; an input the agent never takes leaves the pane unchecked until a later hook, which only delays a check (with-hide/hide-private#600, where a check read the bell Hide had just typed into an idle Codex as `not_empty` and waited a minute).
The engine can report the turn `working` before its hook reaches the core; a hook within ten seconds of that, with no key since the turn began, still marks the turn, while a hook after a key typed during the work is a queued prompt and marks nothing, since the composer may hold a newer draft.
`empty` passes the version for good.
Anything else is a miss, not a verdict on the version: one pane can show a dialog, a named session's rule or another screen the declaration does not place while every other pane reads fine, and on 2026-10-30 one such check turned Claude Code 2.1.314's release off for every pane all day.
The version's drafts hold as before (`version_unconfirmed`), and it is checked again at a later known-empty moment, one minute after its first miss, the wait doubling with each further miss up to an hour, so a version whose screen did change costs one read an hour; a failed read is no miss and waits for the next moment.
Each check is logged as `composer.version_checked` with the agent, version, verdict, the step that stopped a miss (`reason`), the misses so far and the wait before the next check (`retry_after_ms`), and kept in `composer-checks.json` in the state directory (`hide_kit::layout::composer_checks`, written by `composer_checks.rs` on a thread of its own) with the misses and the last one's step, so the cause outlives the log's rotation; at most 128 versions are kept, the oldest dropped first.
A file an earlier build wrote, whose failed checks were final, reads as those versions not yet confirmed, checked at the next moment; a missing, damaged or other-version file is ignored with a `composer_checks.discarded` diagnostic, and every version is checked again.
The version is the installed program's, so a pane still running the program from before an update is judged by the newer version's check until it restarts.
The agent journey's `composer` cell checks every declaration nightly on each system lane ([VERIFICATION.md](../VERIFICATION.md#agent-journey)).

### Words left in the terminal's input

Words can stand in an agent's terminal input that no conversation box shows: the operator typed them in terminal mode and switched to the conversation, or Claude Code (and newer Codex) gave a turn's words back there when ■ stopped it before it did anything.
Typed after them, the operator's next words from a conversation box would go out joined to them (`로그인 버그 고쳐줘회원가입도 봐줘`).
Hide never erases, moves or edits those words; it reads them by the same declaration letters are held by, and only for an agent version letters trust that read for (`Runtime::trusted_composer_read`: a version whose check passed, this machine's or the device's), and does two things only.

- A send never types over them.
  `operator_input::write`, the one write a session's conversation box (beside Desk and in a pane's conversation mode), a phone's reply and the operator's waiting line share, reads the pane's composer right before it types words (`Typed::Words`, `Typed::AtRest`) and types nothing while it holds text: the write answers `terminal_holds` with the words read (`Composer::shown`, the declaration's own lines that are no placeholder, as the screen draws them), the box keeps its words unsent, and a waiting line stays at the head, paused as ■ leaves it.
  Only that positive verdict refuses: an agent with no declaration, a version whose check has not passed (logged `leftover.composer_untrusted`), a screen with no composer where it is declared, or a read that failed types the words as before (logged `operator_input.composer_not_read`), since a misread there would refuse every send with nothing in the terminal to fix; letters still hold on those screens.
  A phone's reply asks the core for that answer before it writes (`Core::composer_kind`).
- One strip over every conversation box shows them: `터미널 입력칸에 남은 말 · <the words>`, after a refused send `터미널 입력칸에 남은 말이 있어 안 보냈어요 · <the words>`, with `그대로 보내기` and `터미널에서 고치기` (`LeftoverStrip`, the desktop's session conversation and the phone's detail alike).
  The core keeps one value per pane (`runtime/leftover.rs`): the words, whether a send was refused for them, and the agent's state sequence and the pane's input generation they were read at.
  A refused send sets it, a send typed over an empty composer clears it, and the doorbell's pass, before it looks at the letters, reads once, off the lock and within its eight engine calls, a pane whose turn a key stopped and that rests (`TurnProjection::interrupted`, from the agent's hook or its record, ■ or the terminal's own Esc), so the strip stands right after ■ too; each read logs its verdict (`leftover.read`: holds, empty or why not), never the words.
  The same pass lets the words go once the state sequence moves (a submission, a new turn, a question) or a key reaches the pane (the input generation), without another read for the same stop; the next send reads again, so the strip never shows words the terminal does not hold.
  A change of the open conversation's strip is announced like any change of the snapshot: from the event or the write's answer that made it, and by the pass itself for the ones it makes.
  Trust is per agent version, so the blind spot of the check above is this read's too, and here a misread refuses rather than waits: a pane still running the program from before an update, or a theme that moves a placeholder's colour for an agent whose declaration names it by colour, can read its empty input as holding words, and every conversation send to that pane is then refused with the placeholder as the strip's words until the operator types in terminal mode (a known limit).

`그대로 보내기` sends the strip's words (`thread_input` with `leftover`, a phone's `input` with `leftover`) as one Enter, typed only while the composer still shows exactly those words (`Typed::Left`); other words come back as `terminal_holds` and the strip shows them, an empty composer answers `terminal_empty` and the strip goes, and nothing is ever erased.
`터미널에서 고치기` shows the pane's terminal: the desktop's terminal mode, the phone's 터미널 tab.
A phone gets the open detail's value in a `leftover` frame when it changes ([files-and-input.md](../adr/0059-mobile-companion/files-and-input.md)); Desk's own conversation has no terminal and no strip.

## A menu the engine reads as a stop

Codex's plan approval, "Implement this plan?", reads to the engine as an ordinary stop rather than `blocked`, and a bell's Enter there picks its first item, "Yes, implement this plan", so a letter would start a plan the operator never approved (measured 2026-10-07 on Herdr 0.9.3, three runs of three, with the menu read as `done`).
What the engine reads depends on the screen rules of Codex's agent definition (`hide-agent-adapter/agents/codex.toml`), and the status guard no longer holds it: they read a Codex title without the working spinner as a stop when no blocking or working rule matches the screen (`osc_title_idle`), and a Codex screen no rule matches reads as a stop too.
The manifest bundled with Herdr 0.9.3 (2026.09.23.1) read the menu `unknown`, which the status guard held (measured 2026-10-07 with Codex CLI 0.160.1 on an isolated server).
Hide reads that wait from the Codex session file instead of the screen (PRD codex-plan-approval-hold).
The label worker's session read, which already runs on each change of the pane's engine state, on its own thread and from where it last stopped, folds Codex's turn records into an agent-neutral turn tracker (`hide-session/src/turns.rs`): `task_started` with its `collaboration_mode_kind`, the `Plan` item a plan-mode turn proposes (or its `<proposed_plan>` reply), `task_complete`, `turn_aborted`, and each person's message.
A plan-mode turn that proposed a plan and finished, with no later turn or message from a person, waits for the operator's approval; the next `task_started` or a person's message ends the wait.
Records the parser does not recognise are not known rather than "nothing waits": a `task_started` whose mode is missing or not one it knows, a plan proposed in a turn whose mode says it runs none, and a person's messages with no turn record at all.
The rule and its basis (codex-cli 0.160.1) are written beside the Codex parser, and nothing outside it names Codex.
The answer is kept with the engine's `state_change_seq` the read was asked under, and it holds for that state only.
A label worker that starts, with a daemon that starts or a device link that opens, runs on a new engine that counts its states from the start again, so it shows no answer it kept, and owes or settles no notice, until it has read each session once, continuing from where the last read stopped with the turns it had folded (`PaneRecord::forget_engine_state`).
The engine can read the agent at rest before Codex writes how the turn ended; that state's read then does not settle a plan-mode turn, so the bell holds and the row shows no wait until the engine's next state is read, because this rule adds no session reads of its own (PRD codex-plan-approval-hold B10).
The same turn tracker reads Claude Code's native `AskUserQuestion` calls and matching tool-result records.
When a supported session reader says a native question or plan approval waits, the bell holds with `awaiting_operator`, except a letter from the agent the wait is on, which is its answer and is held only by what would take the typed keys, a prompt on the screen or a menu over the composer ([A letter from the agent it waits on](letters-while-working.md#a-letter-from-the-agent-it-waits-on)).
This includes Codex 0.162.1's `request_user_input_async` question, which stays open after Codex returns to work or stops, until its reply arrives.
The hold is what keeps a wake from landing on it: in an isolated Codex 0.162.1 TUI (2026-10-15) the question is plain assistant text over an ordinary composer, and a bell-shaped line plus Enter was submitted as an ordinary prompt that started a new turn, writing no reply, so the question stayed unanswered in Codex while Hide would have read the person's message as the end of the wait.
For an agent whose read reports turns, a state that no read has settled holds the bell too, with `session_unread`: a session file not found (Codex is looked up in its seven newest day folders), a failed read, a device helper that predates the field, a read still behind the engine's newest state, a record past the line cap the read could not structure or more native questions waiting at once than the read keeps (each until the next turn starts or a person writes; `docs/ARCHITECTURE.md`, What the last turn waits for), or a daemon that does not hold the label generator lock and so reads nothing.
That lock is one per engine and taken by the node with `flock` (`hide_host::label_lock`, asked for by `hide-core/src/labels/generator.rs`): the operator's single daemon lacks it only while another hided follows the same engine (a candidate or development daemon pointed at the operator's engine folder, even with a private HOME), or, after a restart that overlapped the old daemon, until its next attempt, at most thirty seconds after the old one exits; the kernel frees a crashed holder's lock.
Unknown is never read as "nothing waits".
When the read refused for a reason reading again cannot clear (anything but a session file not found yet or one that changed during the read: a record over a cap, an owner that does not match, a helper too old), the hold would last until the session reads again, which nothing may bring, since an agent's letter has no deadline (PRD letters-missions-simplify D-15), so Hide says so instead of only logging it: the sender of each pending letter held on it is given that letter's cell, standing while the read refuses and gone once the session reads again or the letter is delivered or ends, naming the recipient, the reader's reason and the `hide letter send <recipient> --force` that types the letter now ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells); Hide's own roles and the operator get none), the recipient's pane wears the `session_unreadable` connection mark ([status-model.md](../status-model.md#not-connected-and-what-fixes-it)), and a mission answer held on it shows `session_unreadable` on the banner ([Missions](pane-commands.md#missions)).
The letter itself stays pending and rings as usual once a read lands; the refusal is kept per pane for the session it was read under, by the labels worker (`refuse_read`), and goes with another session or a read that lands (`hide-core/src/runtime/unreadable_letters.rs`).
Kinds whose session readers report no turns retain the other delivery guards; this does not enable a new bell target.
"No, stay in Plan mode" writes nothing to the session (measured with Codex CLI 0.160.1), so the wait, the hold and the row in Needs You last until Codex's next turn starts or a person's message is written.
The first start of a build with this rule resumes a stored session at its last person's message, after that turn's `task_started`, so a plan already waiting then is not known until the engine's next state; that start holds the bell rather than ringing it.
The rule reads the session the engine records for the pane, so a pane reported with another session is judged by that session.
It guards against hide's own bell, not against a process of the same account, which could append records to the session file or type into the pane with `hide pane send` or from another terminal attached to it.

Before typing a letter into an agent whose composer has a declaration, Hide also reads that composer and requires it to be empty, using the same parser as a forced send.
This protects text even when a late status update covered the key in the draft record.
A nonempty, unreadable or truncated screen keeps the letter pending without spending a bell; retry uses the existing bounded backoff, and a new key or state generation invalidates the read before any write.
This adds one off-lock screen read per eligible attempt within the doorbell's existing eight-attempt pass cap, with no added work per key.
