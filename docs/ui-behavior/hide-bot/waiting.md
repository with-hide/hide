# What waits over a bot's main box

- Code: `web/src/checks.ts`, `web/src/components/desk/checks-tray.tsx`, `web/src/mobile/botChecks.tsx`, `web/src/components/open-asks.tsx`, `web/src/deskLimit.ts`, `hide-core/src/runtime/desk/checks.rs`, `hide-core/src/runtime/desk/limit.rs`
- Index: [hide-bot.md](../hide-bot.md)

## What waits over the main box

Everything of the bot that waits on the operator stands in one place, `확인할 것 N` over its main box, on the desktop and the phone alike, so nobody has to find a thread to learn that it waits (operator, 2026-12-22, mission-181; `useChecksTray` in `web/src/components/desk/checks-tray.tsx`).
The core alone decides what is on it and in what order (`desk_threads.bots[].checks`, `Runtime::desk_checks`), and answers each kind so:

| What waits | What answers it |
| --- | --- |
| A question of the bot's own, a thread's or an automation's thread's, a reply Hide AI read as one among them | Its choices, the first on the ask's amber, and `직접 쓰기` (`직접 답하기` on the phone, the one word of its question card in a thread), which puts it over the box's words ([Answering a question from the box](../session-thread/waiting-line.md#answering-a-question-from-the-box)) |
| Hide's own question for using the screen, an automation's call, work lost with a device or [cut by an end of Hide](threads.md#a-thread-at-the-right) | Its two answers alone; the first of them has no `×` |
| A mission's question | The mission's own card with its choices, as over its thread's box, or one line and `미션으로` while the window has nothing of it to answer; the phone opens the mission's page |
| A session a thread started, once the thread left it to the operator | `세션으로 가기`; the phone, which opens no session of a thread's, opens the thread |
| An approval, an agent signed out, off or not installed | One line and `스레드로`, since what it approves is read there |
| A thread whose turn failed, or whose process ended with a message not answered or one waiting behind it | `다시 시도`: the message it was cut in goes again once with its files, as whoever wrote it and with the question it answered, then what waited behind it, once each; an automation's run runs again (`Runtime::desk_thread_retry`, which the thread's line and its notice press too); past its agent's usage limit `다른 에이전트로 이어 가기` stands first ([below](#a-usage-limit)) |
| An automation stopped for a person | `다시 켜기` |

They stand oldest first, read or not, until answered or put away; the oldest is open with its buttons and the rest are a line each, the question's first line alone, two on the phone, which a press opens in its place.
The question that takes an answered one's place, a mission's card too, takes no press for half a second, so the second press of a double tap does not answer it unread (`DOUBLE_TAP_MS`).
A reply Hide AI read as a question is a guess, so it leaves once the operator read that reply in its thread, which keeps it over its own box: guesses had stood here for up to 19 days, all of them read (operator, 2026-12-24).
Only the thread opened, or read by `읽음으로 표시` or the bot's `모두 읽음으로 표시`, is that read, never its bot telling the result in the main conversation (`ThreadLine::operator_read`, `bot_told`), and `안 읽음으로 표시` stands it here again.
A bot writes the request alone on that line; an open card keeps its lines.
Its name, `#n <title> ›` with an automation's bolt, opens the thread at the question or the approval, wherever the thread was last read, or goes to the bot's own question in the conversation; a thread that waits on anything else, such as one that stopped, and one whose guest's reply to the operator Hide AI read as a question open where they were read (`checkItem`).
An answer given here goes to the thread that asked, says that it was given here (`DeskThreadSend::from_conversation`), so what comes of it is told here, and the same question leaves that thread's `확인할 것`, 내 차례 and here together, wherever it was answered.
`×` at the end of every line, open or not, says `답하지 않고 치우기` and puts one away as it does in its thread; `모두 치우기` in the head does it to all that have a `×`, from two on, in one event (`desk_ask_fold` with their `ids`).
What was put away stands on one line at the end while the room stays drawn, one struck through and several as `3개 치웠어요`, whose `되돌리기` brings all of it back (operator, 2026-12-24).
The part is at most twelve lines or two fifths of the window tall, scrolling inside, the open question's buttons in sight, so box and talk stay in view; its head folds it to one line with the oldest question's words, kept per bot: by the core on the desktop (`checks_fold`, `DeskBotSide.checks_folded`), by the phone on it.
A question of a bot of another device stands the same and, while its device is away, says that its answer waits for it, with nothing to press.
No `볼 것` of a thread's Views stands here (operator, 2026-12-23): the bot's message about the result opens the thread, and what the conversation itself opened stays in the same tray under this part as before.
The bot's own question is one line in the conversation where it was asked while it stands here, so its buttons stand once.
The main conversation holds up to 16 questions of the bot's at once, and a new one replaces none (operator, 2026-12-22): past that the oldest put away gives its place, and with none the bot's next question is refused (`desk_ask_full`).
One asking stands once: a card the bot puts up while it only tells one thread's result, with no question of that thread told as standing, asks what that reply asks; otherwise it asks for the threads the bot names among those whose results it was told (`hide thread ask '#<thread>:<item>' --thread <n>`, `ThreadLine::relayed`); its answer names them to the bot, and two threads that ask by cards of their own stay two lines.
A thread's finished reply is its bot's result once, whatever question stands, one Hide AI read too; the bot is told that it waits here, was put away (`Runtime::desk_unanswered`) or was answered, does not raise it, may end silent and cannot replace it (`desk_ask_stands`, `desk_ask_put_away`).
A turn that left only its card, or whose card has `--no-result` (it finished nothing) with no file or automation on its reply, is no result, and `×` sends the bot nothing.
What follows an answer is told where it was given (operator, 2026-12-28): one given over the main box or in its words brings the thread's next finished reply back to the bot, and one given in the thread goes on there alone once its result went back, however often it asks again, so a talk held in a thread is not told twice; the core's rule is in [ownership.md](../../status-model/ownership.md#work-a-hide-bot-thread-keeps).
A thread that asked by a card asks by it alone, whatever Hide AI reads in the words beside it, and a mission's question stands once, on its card.
A guest bot's failed turn stands in the thread it takes part in, its notice and its line here, and the press there sends the guest its message again.
A thread that stands stopped with every message answered, its process ended or its mission stopped by the operator, offers no `다시 시도` and says no failure (`row.stop_settled`), and the press sends no answered message again.
A stopped thread leaves the list as its next turn starts, by the press or as a message comes; a turn its agent starts by itself leaves the failure standing until one ends done: behind a turn that failed what waits goes on, and behind a process that ended it waits for the press, in the thread too once `×` put the stop away.
N can be more than the amber count of the pill in the room's head, which counts threads in 내 차례: a thread stopped by an error rests in 읽을 것, and an automation stopped before it had a thread has none.

Words just typed in the main box count too, and only as far as the bot says they answer something, since they may be about anything: with one question of its own standing too, a message about something else leaves it standing.
Every message carries the open questions to the bot, whatever its agent (`Runtime::desk_with_checks`), and the bot passes the words on with `hide thread answer '#<thread>:<item>:<message>'`, the name the message brought: the core takes the words of that one message, never the bot's and never what the operator asked beside it, sends them to that thread as the operator's own answer, once however often the command runs, and refuses it in a turn that answers no message of the operator's or only one that was a card's answer already (`desk_answer_no_words`) and for what only a card or a mission answers (`desk_answer_on_card`).
When the bot cannot tell which question they are for, it asks, and nothing is answered.
A question Hide AI read that left the list as its thread was opened, after the message that brought its name, still takes that message's words.

## A usage limit

A turn its agent's account had no usage left for says so with the time it opens, as far as the agent says it, in its notice, its line, `확인할 것` and under the box: `Codex 사용 한도를 다 썼어요 · 1월 19일 오후 5:32에 풀려요` (`DeskLimit`, `hide-core/src/runtime/desk/limit.rs`, `web/src/deskLimit.ts`).
Claude Code, Codex and Grok name it over ACP, Grok a rolling window and no time; where the agent names none, the usage Hide reads of that account does, else the agent's own line stands; Pi, omp and Antigravity name none, so theirs look as any other end.
While it stands `다른 에이전트로 이어 가기` comes before `다시 시도`, in `확인할 것` and in the box, and sends the message that turn was cut in to the one picked, once; an automation's thread keeps the retry alone (`DeskLimit::fixed`), and what waits behind is held and goes after that message, until a new message of anyone's goes there, which lets it go on.
A turn that ends as done with nothing but thoughts for the operator's message reads `답을 끝내지 못했어요` with `다시 시도`, since Pi's connector ends a refused turn so (`Runtime::desk_left_unanswered`); a turn no message of theirs began may end in silence.
