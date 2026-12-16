# Ask with a hotkey: a picture of the window and a click at a place in it

- Code: `desktop/src/main/ask/act/shots.ts`, `desktop/src/main/ask/act/hit.ts`, `desktop/src/main/ask/act/actHost.ts`, `desktop/src/main/ask/act/scene.ts`, `desktop/src/main/ask/capture.ts`, `desktop/src/main/ask/physical/takeover.ts`, `desktop/src/main/ask/physical/step.ts`, `hided/src/app_cli.rs`, `hide-core/src/runtime/desk.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

What an agent reads of another app is what its accessibility gives ([Acting inside another app](ask-window.md#acting-inside-another-app-hide-app)), and some of what a person sees is not in it: a row the list leaves out, a button drawn on a canvas.
For those the agent looks at a picture of the window and points at a place in it, as computer-use tools do, while the rule that holds for every step still holds: the person's mouse and keyboard are never taken without asking (operator decision of 2026-12-16).
Refs come first: the hotkey conversation's guidance (`with_context`) says to use them, and to take a picture only when what the agent needs is not in the read.

## The picture

Rule: `hide app screenshot [--app <name>] [--window <id>]` saves a fresh picture of the target window, chosen as any act's ([the target](ask-window.md#acting-inside-another-app-hide-app)), and answers its id, its size in pixels and the file's path, which the agent opens itself; nothing in the window is read or done.
The picture is the window alone as the system draws it, whatever stands in front of it, taken the way a pick takes one (`windowPicture` in `desktop/src/main/ask/capture.ts`): a JPEG at most the bundle's long edge (1,568 pixels) and the window's own pixels.
Each conversation keeps its latest picture of each window it looked at in its turn under way, its earlier turns' pictures going as a later turn begins; 16 in all, the oldest dropped with its file, and a file whose removal failed is counted until a later try removes it, a new picture refused while such files fill the cap (`Shots` in `desktop/src/main/ask/act/shots.ts`); the folder (`ask-screenshots` in the app's profile) is emptied when the app starts, when Ask with a hotkey is turned off and when the app quits.
No picture is taken while Ask with a hotkey is off (`host_unavailable`), and one the system did not give (no Screen Recording on macOS) is refused `read_failed`, saying where to grant it.

## A click at a place

Rule: `hide app click --xy <x> <y> --screenshot <id> [--why <words>] [--final]` presses what stands at that place, `x` and `y` in the picture's pixels from its top left, and `--why` says in the agent's words what the press is for, the line the operator is shown if they are asked.
It goes, or is refused, in this order:

| Step | Refused, with nothing pressed |
| --- | --- |
| The picture is the window's latest for this conversation, from the same turn, and the window stands where it stood and is as large, in the first look at it, in the screen's order read next and in the read of the window; with no window named and none asked over, the window is the picture's own, still open as the same app | `stale_ref`: take a new picture |
| The place is inside the picture; it is mapped back by the part of the screen the picture shows (points on macOS, pixels on Windows), to the unit the pixel's middle falls in, so a pixel beside a boundary stays on its side | `invalid_request` |
| No other window stands over the place, in the screen's order read now, Hide's own main window included; only Hide's small windows are passed over (the idle pick overlay, the small window and the mini), which a background press goes through and a screen step moves past; a window covered elsewhere but not at the place is no matter; a covered place's picture may be stale, and a screen step could not reach it | `element_not_found`, or `read_failed` when the order could not be read |
| The app's own accessibility says what stands there, asked of the target app alone (`hit.ts`): on macOS `AXUIElementCopyElementAtPosition` on the app's element, run by the system's `osascript`, and the window the answer sits in must be the target; on Windows MSAA's `accHitTest` from the target window's own object down. Neither moves the pointer, the focus or the front window, and only places come back, never a name or a value | `read_failed` when it did not answer; `element_not_found` when the answer is another window of the app |
| That line of parts is laid over a read of the window now (`aimAt`); where the app's answer stops at a part the read sees inside (Windows' MSAA stops at a browser's page), the read's own parts at the place go on down while one part alone holds it at each level, an empty box passed over; two parts side by side there tell nothing of which is drawn over the other, and are not guessed between. The part pressed is the nearest control on it that does the same thing wherever it is pressed (a button, a link, a row, a tab), never one that holds others of its kind (a section of rows); a part that only says it can be clicked counts when its middle does what the place does: it holds words and nothing worded or pressable off the way down to the place, so never a canvas, whose middle may be another drawn button | `element_not_found` when two parts there hold neither the other; `read_failed` when the read was cut and holds none of it |

What stands there is told with the result (`found`: its role and name, and the entry of a list it sits in), for the agent to hold to what it meant; when `--why` names another entry beside it of the same list and not this one (the row next to the one meant), nothing is pressed and both names are told (`element_not_found`).
A control found there is pressed as a ref is, through the same ladder and checks: a step that is hard to undo is asked about first ([ask-confirm.md](ask-confirm.md)), the reader presses it once in the background but where Windows would make that a real double click, the arrow shows where it lands, a press with no effect seen is never made again by itself, and the write lock and its drafts hold as for any click.
With no control there (a button drawn on a canvas), the reader's press is not made, since it would land in the part's middle; the place itself is pressed: on Windows a click posted to the window's own queue where its kind takes one, which ends `unconfirmed` with no question, since such a place tells accessibility nothing of its effect, and the agent takes a new picture to see it before anything is pressed again; else the real mouse at exactly that place, asked for as any screen step, its fingerprint taken for the place pointed at (`pointed`, which `sceneOf` holds the step to).
A place with no control that is hard to undo is never pressed there (`send_by_user`): a confirmed step is made by its control's own press, and a place has none.

Why: on the operator's own Slack the agent could not open a sidebar channel the read did not give it, and some controls have no accessibility at all.

## The real mouse once per app

Rule: the operator is asked for the real mouse in an app for the conversation, and the question and what the agent is told say so; once they allowed a screen step in an app's window, the same conversation's later screen steps in that app (its process and its name, so a process number another app took again asks anew) run without a question: the result says `screen step: running`, the mini shows `화면 쓰는 중 · 멈추기` as for any allowed step, and 멈추기 stops it and takes the leave back: what waits on it does not run (`stopped`), and the next step asks again. How the step before ended is told with the next one's `running`, never lost under it.
A step that may already have run (`mayHaveRun`) is asked about each time, since the operator looks first, and a step that is hard to undo is asked about on its own card each time ([ask-confirm.md](ask-confirm.md)).
At most 32 conversation and app pairs are kept, the one used last kept longest, and all are forgotten when Ask with a hotkey is turned off or the app quits (`Takeover.mouseAllowed`).

Check: `desktop/src/main/ask/act/pointed.test.ts`, `desktop/src/main/ask/physical/takeover.test.ts` (`asks for the real mouse once per conversation and app`), `hided/src/app_cli.rs` (`a_click_at_a_place_names_its_picture_and_a_screenshot_acts_on_nothing`), `hide-core/src/runtime/desk/thread_call.rs` (`hotkey_prompt_carries_agent_neutral_app_act_guidance`).
