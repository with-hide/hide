# Replying and answering

- Code: `web/src/mobile/Detail.tsx`, `web/src/mobile/sentWords.ts`, `web/src/mobile/later.ts`, `web/src/mobile/giveBack.ts`, `web/src/mobile/QuickKeys.tsx`, `web/src/mobile/KeyChooser.tsx`, `web/src/mobile/HeldKeyField.tsx`, `web/src/mobile/terminalKeys.ts`, `web/src/mobile/Attachments.tsx`, `web/src/mobile/uploads.ts`, `web/src/mobile/pickFiles.ts`, `web/src/mobile/Dictation.tsx`, `web/src/mobile/QueueGroup.tsx`, `web/src/mobile/AskCard.tsx`, `web/src/mobile/AskChoices.tsx`
- Index: [phone-app.md](../phone-app.md)

## The reply field

A reply or quick key sent while its pane is being forked waits for that fork under the same 64 KiB and 30-second holder bounds as desktop input.
The phone reports success only after the engine confirms the write; a holder refusal gives the reply text back and shows the existing send-failure line so the operator can retry once the pane is ready.
A pane outside the desktop's attached tabs remains writable without attaching it or moving the desktop's keyboard.

Every other detail view has a rounded reply field with a round send at its foot, whose border stays as it is in focus with no ring, as the desktop's conversation box keeps it (a red border still marks a reply past its limit), and the terminal tab alone has the quick keys above it, where the field's hint is `터미널에 보내기` (Doop 05); a reply is sent with Enter after it; from the conversation and a View it leaves the field at the press ([Words on their way](#words-on-their-way)), and over the terminal, which draws it itself, it stays until the computer took it; a failure leaves the text in the field with the reason under it, and the computer taking it moves no cursor, which may by then stand in the field of a held key.

On a computer that answers from the phone (its hello says `answer`; every computer from this version on) the field takes several lines: the keyboard's return key writes a new line and only the send sends, the field grows to six lines ([Parts every screen shares](shared-parts.md#parts-every-screen-shares)), and the reply reaches the agent as one message, new lines and tabs kept, as the desktop conversation's input sends it; a reply too long for one phone message is named before it is sent (`답장이 한 번에 보내기엔 너무 길어요. 나눠서 보내세요`).
A computer before it keeps the one-line field, whose reply over 2,000 characters is named before it is sent.

In the app the field dictates over the conversation and over a View, with 🎤 before the send as a bot's box has it ([On the phone](../voice-input.md#on-the-phone)); over the terminal, whose reply is typed into it, there is none.

When hide cannot tell whether a reply reached the pane, the line says so and asks the operator to check the terminal before sending it again.

## Words on their way

A press on send empties the field at once and puts the words at the conversation's end as the operator's bubble, with a small ring beside it until the computer has taken them (mission-186, `web/src/mobile/sentWords.ts`); the conversation goes to its end, wherever the reader was.
The computer's record then shows the same words, and they take the bubble's place in the one change that brings them: the words are never there twice, never missing, and nothing moves, so the ring stands beside the bubble, where it takes no room.
Files sent with the words stand in the bubble as they do in a sent message; blank lines at the end of the words are not sent.
Words said while the conversation is still being read stand at its foot, where its last message will be.
Where the computer will put the words in the waiting line (the agent works, others wait, or a message just sent will have it at work, which one that starts with `/` need not), they stand at that line's end from the press, with the ring where a line has its `✕`; when the computer decides otherwise they follow its answer.
The next message can be written and sent while one is on its way: they leave in the order pressed, each once the one before was answered, at most eight of one conversation and 32 in all, past which send is off until one goes and the line under the field says so (`보내지 못한 말이 너무 많아요. …`); ■ goes before those that wait.
Words the computer did not take leave the conversation and come back to the field in front of what was written since, with those that waited behind them, in their order and with their files, and the reason stands under the field; the reason and the files wait there when another screen is open by then, until that agent is opened again and the words are sent or cleared (a bot's, until they change), and a computer of one-line replies gets several back on one line (`web/src/mobile/giveBack.ts`); the same words sent again as they were go under the same request, so a computer that did type them types nothing twice.
The reason leaves with what it is about: `파일을 다시 올리는 중이에요` once the files are in, and any other once the last file of a field with no words is taken off; files that wait for another agent's field go when its pane ends or its reply made room for newer ones.
A lost connection gives nothing back but a message whose files are gone ([Words said with no link](#words-said-with-no-link)).
A message is known in the record by its words, its order and where the record stood at the press: the first line after that place that says the same, one line for one message, so the same words sent twice are two bubbles and then two messages.
Nothing is hidden by a timer: a taken message whose words the record holds otherwise, or never, such as a command, stays until the record goes on past it (a later message of this phone's, a turn after it that was answered, or, for a command, anything its agent writes after it).
A bot's conversation and its threads do the same from their box ([Bots](bots.md#bots)).

## Words said with no link

With the link lost the field of a conversation, an agent's or a bot's, stays on and so does its send (mission-186, `web/src/mobile/later.ts`): the words stand as a bubble with their ring, and are written to the phone with the request they go under, so they are there when the app is opened again ([What the phone keeps](../../adr/0059-mobile-companion/kept-on-the-phone.md#what-the-phone-keeps)).
The write takes a moment, so an app killed within milliseconds of the press can still lose that message; a phone that cannot write it gives it back to the field with why.
A message already on its way when the link goes, and those waiting behind it, stay the same way, each its own.
They go when the app is open and linked again, in their order, each once; nothing on the screen promises more than that.

They go by themselves only where the conversation stands as the screen they were written under drew it: its agent, or its bot, has said nothing more and asks nothing else, and an agent's pane runs the same session.
That holds while the agent works too: one that went on talking moved the conversation, though its state is the same.
A bot's reply moves it once it is done, which is when the phone draws it; until then words that go wait in its line as any sent while it answers.
The operator's own words do not move it, wherever they were said.
What stood on the screen counts, not what the list knew: the computer names where the conversation stands with the words and the card it sends, and the phone keeps the name that came with what it drew; under a kept copy that no longer draws a question that waited, or a conversation read back from its end (a found message, a long one scrolled up until its newest left the page), it keeps none.
All that waits in one conversation is judged at once, before any of it goes; where one may not go, neither do those said after it.
Words that open a new thread have no question before them and go, and an answer to another thread's question goes while that question waits.

Else, or where it cannot be told (a computer from before it named that, a conversation that had not been read), the bubble loses its ring and carries `보내기` and `되돌리기` (`SentChoiceRow` in `web/src/components/conversation/sending-ring.tsx`): the first sends the words now, off while there is no link, and the second puts them back in the field before what was written since, where they are as any words not sent yet.
Words said later go at once past one that waits for the person.

A message that was on its way is asked about first: the phone asks the computer whether it has that request (`known`, [Files and input](../../adr/0059-mobile-companion/files-and-input.md)), which types nothing, and only one it never had goes on to be judged.
Where nobody can say, since Hide restarted on the computer meanwhile, or the computer is from before it could be asked, the person decides, under a line that says `갔는지 알 수 없어요`; the bubble goes by itself once the conversation is read and shows the words.
A bot's messages carry a key the core keeps with them, so theirs is known after a restart too.

A message with files waits with them and goes the same way, one that was on its way and one said with the link lost alike (2026-12-30, with-hide/hide#4670; before, it came back to the field with a red line).
The phone holds the files until the computer took the message; once the link is back those the computer does not hold go up again, and only when every file of what waits in the conversation is in is it judged and sent, so what is said there meanwhile counts.
While it waits, the bubble keeps its ring over `되돌리기`, which puts the words and the files back in the field: from the moment the loss lasts ([A computer out of reach](../../DESIGN_GUIDE.md#the-phone)), and while its files go up beside `파일을 올리는 중이에요 (1/3)`, how many of them are in; one the computer may have already, asked about first, says `갔는지 알 수 없어요` there too.
One of its files that fails brings it back to the field with those said after it, the failed one to be pressed there.
A computer that holds a file no more though the link stood (`attachment_lost`) is sent the files again and then the message, once; the second time it comes back with why.
The files themselves are never written to the phone: when the app was closed meanwhile the message comes back to the field, once the computer says it never had it, with those said after it and a line under the field (`앱이 닫히면서 파일이 없어졌어요. 파일을 다시 붙여 보내세요.`); where nobody can say, it has `되돌리기` alone.
Not kept for later, as before: keys, ■ and replies over the terminal or about a View, with their files, a choice, a merge, a start, a bot card's answer, a turn of talk mode, and another agent picked to go on.
What waits belongs to the computer it was said to and comes back to its conversation when that computer is opened again; it is let go after seven days, or with the pairing, and words to a conversation the computer says is gone no longer count among the 32.

## The quick keys

The quick keys stand six to a row (`web/src/mobile/QuickKeys.tsx`, with-hide/hide issue 3978): at first `Ctrl`, `Alt`, `←`, `↑`, `↓`, `→`, and under them `Esc`, `Tab`, `⇧Tab`, `Ctrl-C`, `✥` and `Enter`, each a button of its own, 48 px tall and at least 44 px wide, with a spoken name (왼쪽 화살표, Escape, Shift+Tab, 화살표 키).
A tap is one key press in the pane's terminal; nothing slides or repeats, and a key takes no focus, so the phone's keyboard stays up under it.
`Ctrl`, `Alt` and `⇧` send nothing by themselves: each lights and holds for the next key alone, tapped on the rows or typed in the field, whose hint then reads `Ctrl과 함께 누를 글자` and which takes the keyboard; a second tap lets it go.
A character typed while one is held goes to the terminal with it and never into the words: it is typed in an empty field over them (`web/src/mobile/HeldKeyField.tsx`), which hides them while it stands, so a Korean keyboard joins it to no syllable there, and they come back as they were with the cursor in its place; a Korean keyboard's letter is read by its key (`ㄱ` is `r`), a letter is a capital only with `⇧`, a new line is Enter, and a key no terminal has, such as Ctrl with a digit, several characters that come at once (pasted, dictated, a suggested word), or one typed while a reply or a choice is on its way, sends nothing and leaves the modifier held.
Opening another agent's terminal lets it go.
A key held for a moment opens `터미널 키` from the bottom (`web/src/mobile/KeyChooser.tsx`) on that key: the keys there now, the one picked moved with `앞으로` and `뒤로` or taken off with `빼기`, the keys that can be added (`더할 키`: `⇧`, `Home`, `End`, `PgUp`, `PgDn`, `Del` and any taken off), and `직접 만들기`, `Ctrl`, `Alt` or `⇧` with a character, its rows breaking as the terminal's do where larger text needs it; `처음대로` puts the first ones back.
A choice applies at once and is this phone's for every terminal of every computer (`hide.phone.terminal-keys` in the browser's storage), at most 18 keys, and the last key stays, since holding one is the way back to the choice.
`✥` sends nothing: it folds every row but its own away and brings them back, lit and spoken as expanded while they show; with `✥` taken off every row stands.
The rows start unfolded, and this phone keeps the last state for every terminal of every computer (`hide.phone.arrow-row` in the browser's storage).
They take their room from the terminal and cover nothing: a terminal read at its bottom keeps its newest line in sight, and one scrolled up to older lines stays where it was.
A row's keys are equal in width until a word needs more, and with larger text on a narrow phone a row of six becomes two of three, so no word is cut.
Keys tapped faster than the computer answers are sent in order, each once the one before it was taken, so `↓`, `↓`, `Enter` picks the choice two down over a slow link too; at most eight wait, and the keys are drawn off until one of them goes.
Until the last of them was taken, send and an ask's `답하기` are drawn off, so a press on one is never dropped unseen; a choice can still be marked.
■ stays pressable: it forgets the keys that wait and goes right after the one input on its way, whether that was taken or refused, drawn taken from the press, and a second press is the same stop.
A ■ the connection dropped before it left the phone says `중단을 보내지 못했어요. 컴퓨터의 hide와 다시 연결되면 한 번 더 누르세요.`, and it is forgotten with the keys when another agent or computer opens or the detail closes.
What waits is forgotten when a key is refused, the connection or the computer changes, or the detail closes or opens another agent, so a key never reaches a pane it was not tapped over.
A computer that takes no key with a modifier (no `terminal_chords` in its hello) is drawn the keys of the rows it takes, the four arrows over the other six at first, and a held key opens nothing; one before `terminal_keys` keeps the one row of five it takes, `Enter`, `Esc`, `↑`, `↓` and `Ctrl-C`; the phone judges it again on every connection.
Keys the terminal took and then lost are told in the line under the field in the words of the desktop's input-lost notice (`대기 중이던 입력을 전달하지 못했어요. …`, [agent-rows.md](../agent-rows.md)): the computer tells the phone that has that pane open (`input_lost`), the keys waiting behind are forgotten, and the line goes with the next thing sent; a computer before it tells none.

## Files in a reply

On a computer that takes files from the phone (its hello says `attachments`; every computer from this version on), the reply field starts with a round `+` (`파일 붙이기`), in the conversation and on a View alike, that opens the phone's own picker, for any number of files at once: the photo library or files on iOS, the system's chooser on Android and in a browser (Doop 08).
A photo is made smaller on the phone before it leaves, its longer side at most 2,048 px as a JPEG at 0.85 without the original's metadata, so its place does not go with it; text, code, logs, PDFs and any other file go as they are.
A photo the phone cannot draw or make smaller is not added, and the line under the files names it (`IMG_0042.jpg 사진을 줄이지 못해 넣지 않았어요`); the original is never sent in its place.
Chromium draws no HEIC, the kind iPhones and many Android phones take, while Safari does; there the line says so and what to do (`IMG_0042.HEIC 사진은 이 폰이 읽지 못하는 형식(HEIC)이라 넣지 않았어요. JPG로 저장하거나 화면을 캡처해 붙여 보세요.`); the one decoder to bring along (libheif) is over a megabyte of WebAssembly under the LGPL for a patented format.
Picked files stand in one row above the field, scrolled sideways past its width: a photo as its thumbnail, any other file as a chip with its type's icon, its name and its size, each with a `×` at its corner that takes only that file off (`IMG_2041.jpg 빼기`).
While a file uploads, a band under its mark fills as the computer takes its bytes; files upload one at a time, in the order they were picked, as soon as they are picked.
A file over 10 MB, a photo measured after it was made smaller, is not added, and the line under the files names it (`trace.json (14 MB) 파일은 10 MB가 넘어 넣지 않았어요`) while the others stay.
A reply takes at most 8 files and 40 MB together, and all that is not sent yet on the phone 80 MB; a file past either total is named in that line with the total (`파일은 모두 합쳐 40 MB까지라 정산표.xlsx 파일은 넣지 않았어요`), and past 8 the first ones that fit are attached and the line counts the rest (`파일은 한 번에 8개까지 붙일 수 있어 3개는 넣지 않았어요`).
Each reason has one line, which names every file of the last pick left out for it and goes with the next pick.
A file whose upload failed is drawn with a red edge and `눌러서 다시 올리기` under its name, and a press on it uploads it again.
A file that is in stays in when the link is lost, for ten minutes on the computer ([Files a phone attaches](../../relay-protocol/sessions.md#files-a-phone-attaches)); the others go up again once it is back, over a line that counts the files that are in, `연결이 끊겨 다시 올리는 중이에요 (1/3)`, until all are.
A link lost three times in a row under an upload, with no file up in between, stops the uploads: the files not yet in turn red, under `연결이 자꾸 끊겨 올리기를 멈췄어요. 파일을 눌러서 다시 올리세요.`
While one is red, a red line names the first of them and why: the computer holds too many files, it could not write the file (`컴퓨터가 IMG_2042.jpg 파일을 저장하지 못했어요. 컴퓨터의 남은 공간을 확인하고 눌러서 다시 올리세요.`), or the upload broke off; it stays for the next red one as one is pressed, beside what was left out (`boxNotices` in `web/src/mobile/uploads.ts`).
The send is pressable once every file is in, or with the link lost once the phone holds every one, with words or with none, and the words and the files leave as one reply: the computer types each file's path in double quotes, then the words, as the desktop conversation sends a reply with files.
The reply owns the files on the bar when it was sent: they leave the bar with its words, and a file picked while it is on its way is the next reply's.
When the computer no longer holds a file that a reply over the terminal or about a View names, or a start, the phone uploads the files again and says `파일을 다시 올리는 중이에요. 다 올라가면 다시 보내세요.`; a message of a conversation waits for them itself ([Words said with no link](#words-said-with-no-link)).
When the relay's 1 GB a day for this computer and its phones is spent, the files not yet in fail with one line, `이 Mac과 하루에 주고받는 1 GB를 다 써서 올리지 못했어요. 24시간 안에 다시 보낼 수 있어요.`, and nothing retries by itself.
A message's files stand under the operator's words as the desktop draws a sent message's, a picture as its preview and any other file as its chip, by the desktop's own parts at the phone's size (`SentFileList` in `web/src/components/desk/desk-chat.tsx`), in a session's conversation and in a Hide Bot thread alike (mission-135 phone-files).
A message names its files by a path at the front of its words, or a file the agent recorded beside them by its path, as Codex does when it takes a photo in as an image; the phone reads each by the name Hide kept it under, never by its folder (`lineFiles` in `web/src/deskComposer.ts`, the desktop conversation's own rule).
A photo this phone sent is drawn at once from what it sent, kept by its upload's id as the desktop keeps what it sent (`keepSent`, the last 32, gone when the app closes); any other picture, sent from the desktop, another phone or before a restart, is read back from the computer by that name, along the way a mission step's kept picture is read (`still_open` with `sent`, `web/src/mobile/stills.ts`), and a press on a picture opens it large in the desktop's picture view (`ImagePreview`).
A picture pasted into the agent's own input is in the session's record alone: the message comes with a name for it and none of its bytes, and the phone reads it back by that name (`still_open` with `picture`) and draws it as the desktop draws a record's image, opening large on a press; until then, and from a computer that sends no name, it is a chip with the photo mark and `이미지`, never tied to a sent photo by its order or its count.
A message of files alone stands as its files with no words.
A sent file that is not a picture is a press on a computer that sends files back (mission-135 tray-phone): it opens full screen in the viewer a View opens in (`SentFileViewer` in `web/src/mobile/Looks.tsx`), read by the name Hide kept it under (`still_open` with `sent`), its text or Markdown drawn (its first 1 MiB when longer, said cut as a View's document is), anything else named with `Mac에서 열어 보세요`, and its back returns to the conversation.
A computer before this version (no `sent_files` in its hello) is never asked for a picture: a picture this phone did not send there stays its name.
A pane of a connected device takes the files the same way, staged on that device so the agent reads the device's own paths; that pane has no conversation on the phone, so its files are typed into the terminal and drawn over no bubble.
A computer before this version shows no `+`, and the reply bar is as before.

## Words that wait

A reply sent while the agent works waits over the reply bar in the pane's [waiting line](../session-thread.md#the-waiting-line) (PRD desk-queue B32).
Until a press opens it, the group shows one line. Only the newest reply is shortened to fit, leaving the state, count, arrow and sending ring in view.
A paused line offers `모두 지우기` and `▶ 이어 보내기` at the phone's touch size. Where the words beside ▶ would crowd the line, the button keeps its icon and accessible name.
Opening the group shows each line's `✕` and, when paused, `보내기`. While the agent works, `보내기` stays off and the line `작업이 끝나면 보낼 수 있어요` under the head says why. Clearing the group offers `되돌리기`.
While the agent works, ■ stands beside the send button, which still sends to the line, as the keyboard's send does; ■ stops the turn and pauses the line as the desktop's does, and a refusal is one line under the bar (B33).
A computer before this version (no `queue` in its hello) shows neither, and its replies are typed at once as before.
Words left in the agent's terminal input stand over the reply bar as the desktop's strip ([Words left in the terminal's input](../session-thread.md#words-left-in-the-terminals-input)), at the phone's touch size: a reply held back for them comes back to the field with no line under the bar, `그대로 보내기` submits the terminal's words with one Enter, and `터미널에서 고치기` opens the detail's 터미널 tab, where the strip stands without it; a computer before this version sends no `leftover` frame, so the bar is as before.

## Answering what the agent asks

On a computer that answers from the phone, what the agent asks on its own screen stands at the foot of its conversation as a card with a warning edge (Doop 03, 04): `확인할 것 · 3분째 기다리는 중` and the question with each choice as a row the card's width and what the agent wrote under it (a choice the agent marked recommended says `추천` at its right), the rows and `답하기` a mission's question draws too (`web/src/mobile/AskChoices.tsx`); or `승인 · 명령 실행 · 1분째 기다리는 중`, `이 명령을 실행해도 될까요?` and the first of the waiting command in a code box, with `허용`, `이 명령은 계속 허용` and its line `같은 명령은 다시 묻지 않아요` (where the agent offers it; on a card that shows no command, such as Codex's, `계속 허용` and `다시 묻지 않아요`, since what it keeps allowing is the agent's) and `거절하고 다르게 하라고 하기`, whose line says the reason goes in the reply below; or a plan with `계획대로 진행` and `계획 더 다듬기`.
A plan approved from the phone never changes the agent's permission mode (폰의 계획 승인은 권한 모드를 바꾸지 않아요): on Claude Code `계획대로 진행` picks `Yes, manually approve edits`, never the row that switches it to auto mode, and a menu whose row reads otherwise is answered in the terminal.
Codex writes a tool call to its session only after it is approved, so its card takes the command from its permission request hook instead: the shell command it asks to run, or `apply_patch: <files>` for an edit, in the same code box and under the same one-line rule, and only while Codex's own dialog shows that same command (an edit's files are answered in the terminal); a request that names none (a tool whose input has no `command`) asks `이 작업을 허용할까요?` with no command, and every agent that gives Hide no command before the operator answers does the same (INSTALL.md, What each system supports).
An approval the computer cannot tie to the one command or plan it waits on (Claude Code writing a file, several calls open at once, or a call its session has not recorded yet) asks `이 작업을 허용할까요?` with no command and no choices, and only `터미널에서 답하기`, since it may be a plan's, whose choices differ.
A command of more than one line, or one the card cuts, is drawn as the card shows it with no choices and only `터미널에서 답하기`, beside `여러 줄이거나 긴 명령은 터미널에서 답해요`: the phone allows only a command the operator sees whole on one line, so a multi-line command is answered in the terminal.
A press marks a choice, which fills its row, and sends nothing; `답하기` unfolds under the rows, and the computer picks that choice on the agent's screen with its own keys, never typing the choice's words; the card then says `보냈어요` until the agent moves on, and a choice for an ask the agent has left is refused with `에이전트가 그새 다른 화면으로 넘어갔어요. 다시 보고 골라 주세요.`.
A choice is refused, with nothing more typed, when the terminal no longer shows what the card asks, and the card offers `터미널에서 답하기` in place of `답하기`: with no menu of that ask on the screen, `터미널에 이 물음이 더 없어요. 이미 답했거나 명령이 실행 중이에요. 터미널 탭에서 확인해 주세요.`; with another command than the card's, including one that starts with the card's command and goes on to a second line, the command broken over two screen lines (where it cannot be told from a command that differs by one space), or the highlight on another row than the next key expects, such as one the operator moved in the terminal, `터미널 화면이 이 카드와 달라졌어요. 터미널 탭에서 답해 주세요.`.
A choice the computer cannot say landed, or one still on its way when the connection drops, gets the same `터미널에서 답하기`, since a second send could press twice; the card keeps it for that ask through a reconnect or the detail opening again, and only a new ask, a new call's or a new question's, offers `답하기` again.
The phone lets such an answer go only once the agent has moved on from that ask for certain; with 256 of them still held, a new choice is not sent and the detail says `에이전트를 기다리는 답이 너무 많아요. 이 물음은 터미널 탭에서 답해 주세요.`
An agent whose screen Hide has no keys for shows the choices dimmed with `터미널에서 답하기`, which opens the terminal tab and its keys ([INSTALL.md](../../INSTALL.md#what-each-system-supports)).
While a question is asked the field's hint is `또는 직접 답장 쓰기`; the card stays where it is while a reply is written, as everything over and above the field does, since taking it away would move the conversation under the finger that pressed the field (mission-184; before, the card folded to one line and the tray stepped aside).
