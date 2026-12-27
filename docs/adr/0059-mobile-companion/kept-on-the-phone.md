# What the phone keeps

- Code: `web/src/mobile/keptStore.ts`, `web/src/mobile/keptTalk.ts`, `web/src/mobile/keptList.ts`, `web/src/mobile/keptBoxes.ts`
- Index: [0059-mobile-companion.md](../0059-mobile-companion.md)

## What the phone keeps

A View the phone drew is kept on it, so it opens at once and with no connection (mission-177; `web/src/mobile/keptStore.ts`).
It is sealed with AES-256-GCM in the page's IndexedDB, under a key derived by HKDF-SHA-256 from the credential the computer let this phone in with, the room as its salt; the key is derived when it is needed, cannot be exported and is written nowhere, so it lives and ends where the pairing does: in the app the credential is a Keychain or Keystore item, in a browser it stands in the site's storage.
A View's id and its agent's or thread's address stand under an HMAC of a second derived key, and its name inside the seal, so what reads without the credential is a computer's room, a size and a time; the seal binds each record to its room, name and time.
At most 50 MiB over every computer, the conversations below among it, and seven days since the computer sent it, the oldest going first, checked on every write and as the page opens; one View larger than all of it is not kept, takes no other's room and leaves the copy before it.
A change list read again keeps the lines read before of a file whose row says the same change, until they are read anew.
The copy goes when the computer answers that the View is gone, was replaced, is refused or is now nothing the phone draws, or lists that agent's or thread's Views whole without it, or a Hide Bot thread's row says its sessions have none open.
Everything of a computer goes when its pairing does, in the one place every end of a pairing passes (`hosts.ts`, `telling`): removed on this phone, refused by the computer, paired anew, and a refusal takes what stands on the screen too; a record whose computer is no longer saved goes as the page opens, and a read still landing is not kept.

What it answers: someone who has the phone's files and not its credential, such as a backup, a copy of the app's data or another app, reads no name, no word and no picture of a result; and a phone a person unpaired, or a computer let go, keeps none.
What it does not: an unlocked phone in another's hand opens what its owner could, a copy adding only that it does so while the computer is off or out of reach; a revoke reaches a phone when it next connects, so one kept offline keeps its copies until they are seven days old; in a browser the credential stands beside the copies, so the seal there holds against no one who can read the site's whole storage; and a page the agent wrote runs in a frame of another origin, which reaches none of it.
A phone that cannot store or has no `crypto.subtle` keeps nothing, and reads each View from its computer.

The newest words of a conversation opened on the phone, an agent's or a Hide Bot bot's or thread's, are kept the same way, so it opens on them at once and with no link (mission-186; `web/src/mobile/keptTalk.ts`): measured before, each open waited a whole read, 0.31 s over a round trip of 200 ms, 0.82 s over 500 ms and 1.33 s over 1 s, the first time and every time after, a session's and a bot's alike.
A copy is the newest 30 messages with the work between them, as many as the computer's first page of a session, and at most 50 conversations over every computer, more than a person goes back to in a day at some tens of kilobytes each, within the same 50 MiB and seven days; the oldest goes first, before any View when only their number is over.
It is written as the conversation leaves the person's sight (its page left, another tab of it, the app put away), so it is what they last saw, and one conversation has one copy, which the next takes the place of; its age counts from when the computer was last heard, so a page left open keeps nothing longer, however late a lost link is noticed.
It holds what was said, as the computer sent it, and nothing the computer decides now: not the question the agent asks, the terminal's rows, what runs, the words waiting in a line, nor words still on their way from this phone; a bot's card and a session's question that waited for an answer, and a call that had not ended, are in the copy and are not drawn until the computer has sent the words anew.
The questions a session left open (`open_asks`, the line over the box) are not of the copy either: the kept list's row says them, so they stand over the box with no link as they do in that list.
An agent's copy names the session it is of, by the short digest its row and its page carry (`session`, `conversation_name` in `hide-core/src/agent_state/tally.rs`: neither its id nor its file), and is drawn only while the pane's row names the same one, a list that says another taking it off the screen; a new title, a sleep, a wake that resumes and a conversation that goes on in its agent's background keep the name.
A thread's copy names when the thread began, so a number used again shows nothing of the one before it; where the phone holds no row of the thread, the computer's page says so instead and takes the copy's place.
A computer before `session` names none, so an agent's conversation there has no copy and is read at each open as before; a bot's has one, since its thread always said when it began.
The copy goes when the computer says the thread is gone, and with everything else of a computer; an agent's stays when its conversation could not be read this once, and one whose pane was closed is drawn nowhere and goes at seven days or past the 50.
A copy of another shape than the app writes, or one that cannot be read, is read as none.

The last list a computer sent is kept the same way, so the app opens on it (`web/src/mobile/keptList.ts`): the newest `meta` (the machines the computer opens, which the hint under the list names), `agents`, `missions`, `prs`, `automations`, `bots`, `notices` and `usage` frame as it came, one sealed record each, its type under the HMAC, so what reads without the credential is a room and a time.
The frames are drawn again by the reader that draws live ones, so a later bundle reads a kept frame as it reads an older computer's, and no second shape of the list exists.
What stands from before the open connection, kept or from before a loss, is the last word only until the computer has said its own: right after `hello` the phone sends `ping` 0 while anything of that kind stands, and since a computer queues all its first lists before it reads what a phone says, its `pong` comes behind them, and every kind that did not come again by then leaves the screen and the store; the open computer and the others on 모든 기기 follow the one rule.
`usage` is the exception: a computer sends it at first only once its core was read, and a limit it has not polled yet as `loading`, so neither says the last reading is gone; the phone keeps it on the screen and on disk (`overReadings`, `readWhole`), and lets it go only for a computer whose `hello` has no `look_code`, one from before both.
Each is at most one relay message, replaced as the next comes and written at most once a second and as the page is left; it is not drawn once seven days old, takes no room of the Views', and goes wherever a computer's Views go.

The words of a Hide Bot box that ■ took out of a conversation are kept as one more such record a box (`web/src/mobile/keptBoxes.ts`), because after `stop_taken` they stand nowhere else and a phone's page is loaded again without its person asking.
They are written before `stop_taken` is sent, which a write that fails holds back, and again at each change of a box that holds such words; the record goes once the box is sent or cleared.

Words the operator sent and the computer has not taken are kept as such records too, one a message, with the request it goes under, the conversation it was said in and where that stood (mission-186, `web/src/mobile/keptBoxes.ts`, `web/src/mobile/later.ts`): the person was told by the bubble that they were said, and the app may be closed before the link is back.
A record is written at the press and at each change of what the message waits for, and goes once the computer has the message or it is back in its field; at most 32 messages, eight a conversation, each seven days from its press.
A message with files is kept with their names alone, so it is not lost while one said behind it goes; a turn of talk mode and anything that is no message are not kept.
Words that waited go only once their record says they may have left the phone, waited for one second at most, past which the person decides: a page closed as they went would otherwise take them for never sent.
A message said with no link that the phone could not write goes back to its field with why.
They go only to the computer they were said to: the records are its room's, and opening another computer leaves them where they are.
Two pages of the app on one phone hold the same message under the same request, which the computer takes once.
