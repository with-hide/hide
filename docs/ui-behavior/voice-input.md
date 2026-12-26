# Dictation and talk mode in a message box

- Code: `web/src/voice/`, `web/src/components/desk/voice-parts.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/components/desk/thread-panel.tsx`, `web/src/components/desk/caret-line.ts`, `web/src/DeskTalk.tsx`, `web/src/talkSend.ts`, `web/src/ask/AskApp.tsx`, `web/src/ask/ask.ts`, `web/src/mobile/botDesk.ts`, `web/src/actions.ts`, `web/src/ws.ts`, `web/src/shortcuts.ts`, `web/src/host.ts`, `web/src/hostAsk.ts`, `web/src/remoteView.ts`, `web/src/i18n/resources/voice.ts`, `web/src/gallery/voiceScene.ts`, `desktop/native/live-speech/`, `desktop/scripts/macos-helpers.mjs`, `desktop/src/main/liveSpeech.ts`, `desktop/src/preload/liveSpeech.ts`, `desktop/src/main/pagePermissions.ts`, `desktop/src/main/host.ts`, `desktop/src/main/ask/askHost.ts`, `desktop/src/main/remoteScreens.ts`, `desktop/scripts/package.mjs`, `contracts/app-identity.json`
- On the phone: `web/src/voice/onDevice.ts`, `web/src/mobile/computerVoice.ts`, `hided/src/mobile/dictation.rs`, `web/src/mobile/appSpeech.ts`, `web/src/mobile/appBridge.ts` (`speech`), `web/src/mobile/Dictation.tsx`, `web/src/mobile/BotBox.tsx`, `web/src/mobile/BotTalk.tsx`, `web/src/mobile/Detail.tsx`, `web/src/mobile/StartSheet.tsx`, `web/src/mobile/botThreads.ts` (`talkBot`), `mobile/ios/App/HideShell/Sources/HideShell/HideSpeechPlugin.swift`, `mobile/ios/App/HideShell/Sources/HideShell/LongDictation.swift`, `mobile/ios/App/HideShell/Sources/HideShell/SoundChunks.swift`, `mobile/android/app/src/main/java/me/grab/hide/android/HideSpeechPlugin.java`, `mobile/android/app/src/main/java/me/grab/hide/android/PhoneSound.java`, `mobile/ios/App/App/Info.plist` and its `InfoPlist.strings`, `mobile/android/app/src/main/AndroidManifest.xml`, `hided/src/mobile/bots.rs` (`Send::spoken`), `hided/src/mobile/phone.rs` (the hello's `spoken`)
- Talk mode's post mark: `hide-core/src/model/desk.rs` (`DeskItem::User::spoken`, `DeskThreadSend::spoken`, `DeskSnapshot::spoken_posts`), `hide-core/src/runtime/desk.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/agent_state/tally/phone/bot_thread.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)
- Engine: `hide-voice/`, `hided/src/voice.rs`, the wire in `contracts/hided-ws.schema.json` (`voice`), and [ADR 0069](../adr/0069-dictation-on-this-machine.md)

## What it does

A person speaks into the message box and the box fills with the words; sending stays theirs.
The bot room's box, a Hide Bot thread's box, a session's conversation box, beside Desk and over its pane alike, and the small window of Hide & Peek dictate, all through the one `DeskComposer` with a dictation key (`voice`), and so do the phone app's boxes, with the phone's own recognizer and the open computer's engine ([On the phone](#on-the-phone)).
A terminal takes keys, not dictated words, on the desktop and the phone alike.
The sound goes to the Hide that serves the window, which turns it into text on that computer and keeps none of it ([ADR 0069](../adr/0069-dictation-on-this-machine.md)): another machine's screen in the desktop window dictates on the machine whose window has the microphone, and the words go where the box sends.
The usage statistics count the first use of a UTC day that produced text as `hide_feature_used:voice`, never the words: the daemon tells the core when a session's words came out (`hided/src/voice.rs`, `Dictation::used`), and the core counts a spoken message as it lands (`desk_thread_send`), which covers the phone's talk mode; a dictation on the phone counts where the computer's words came out.

## The button and the chord

🎤 is a quiet icon button right after 📎 in the box's bar (in the small window after its `앱 붙이기` icon and 📎), and the bar's first control in a box with neither; in the one-line box it stands before send (`VoiceButton`).
Hovering it says `말로 쓰기` with the chord the registry gives on this system: `⇧⌘S` on macOS, `Alt+Shift+S` on Windows and Linux by the rule, since `Ctrl+Shift+S` is Save file's there ([navigation.md](navigation.md#keyboard-shortcuts-per-system)); in a box that talks it adds `두 번 누르면 대화모드`.
The chord pressed again within 450 ms (`CHORD_TWICE_MS`) is talk mode's, and the dictation its first press started becomes the talk's first turn in place, on the same session ([Talk mode](#talk-mode)); one press stays dictation, and a held chord's repeats are that one press.
The chord is the registry's `voice_input`, listed in Settings › Shortcuts and rebound there, and answered only by the box that holds the keyboard (`passthrough: "message_box"`): the window never runs it and the app menu carries no accelerator for it, so in a terminal the keys reach the program as before.
While an input method composes (a Hangul syllable not yet finished), the chord is the input method's and does nothing, as every chord of the registry does then (`composingKey`), so the syllable stays whole; the chord pressed after the composition listens.
The small window reads the desktop app's stored chord, as the main window does.
The approved mockup's second ⇧⌘Space press to start listening in the small window is superseded by ⇧⌘S in every box (operator, 2026-12-18), so it is not built.
A page that cannot record (no secure page, no media or worklet interface) draws no 🎤.

## Listening

A press, or the chord, starts listening in that box; the same press or chord again, ↵, or `다 말했어요 ↵` ends it.
The microphone opens first, and the session starts on this computer's engine only once it is open, so a system's consent prompt left standing holds nothing there; a cancel or a refusal while it opens starts nothing at all.
A press made while the window's connection is down does nothing, and a press that waits for the model's first state stops waiting after ten seconds with no answer: neither starts the microphone later.
While it listens, the box shows the words heard so far in place of what was written (which stays, hidden, with its caret): each confirmed phrase in normal text colour (`text-foreground`), followed on macOS by the words currently being spoken in grey (`text-subtle-foreground`) from Apple's on-device speech recognizer, or three breathing dots (`···`) where live words are absent (Windows, Linux, a browser, or a Mac without permission or an on-device model) (`VoiceWords`).
The bar under it is a lime dot breathing on the working dot's motion, a small waveform of the sound's loudness, the elapsed time, `취소 esc`, and the lime `다 말했어요 ↵` at its end (`VoiceBar`); the one-line box draws the dot, the words and the stop as `✓ ↵`.
A phrase confirms in normal text colour when the person pauses for 360 ms (`PHRASE_PAUSE_MS`) plus the time to transcribe it, since the local engine transcribes phrase by phrase.
Live words on macOS are display-only (`VoiceSession.live`) and never reach the filled box or a sent message: only the local engine's confirmed text fills at the caret, and `esc` clears both live words and confirmed phrases.
The window sends no language hint (`language: null`) to the local engine so it detects each phrase's language in place (reusing the single encoder pass) rather than applying the app's interface language silently, which would mistranslate speech spoken in another language; the daemon's `voice_start` wire still honors a `language` hint when a caller sends one.
The first load after Hide starts takes 5 to 13 seconds (SHA-256 verification and Metal shader build on macOS); when a session starts while the model is loading or unloading, the box listens and takes audio all the while, showing `받아쓰기 준비 중 · 처음 한 번만 걸려요` until the model is ready.
Once loaded, the model stays in memory across sessions and warm-ups until 45 minutes pass without either (`IDLE_UNLOAD`, spanning a typical 5–30 minute coding or agent turn without reload churn while releasing memory after a meeting or break), then unloads in place and returns its footprint (on macOS Metal, `phys_footprint` drops from ~680–784 MB loaded to ~66–68 MB unloaded, returning 90–92% of loaded memory; zero bytes when dictation is never used or no model is downloaded; CPU footprint on Windows and Linux unmeasured).
Focusing any box with 🎤 (`DeskComposer` `onFocus` via `prewarmVoice`, sharing the one focus point with macOS live-speech prewarm) sends `voice_model_warm`; the engine loads the model ahead when it is on disk or restarts the 45-minute idle clock when already loaded, so pressing 🎤 after entering the box waits for no load (if focus stayed inside the same box past 45 idle minutes, pressing 🎤 or its chord reloads in place—about 176 ms on macOS Metal—while taking audio with no loss; missing models, unsupported processors, active sessions and repeated calls are skipped in the engine, identically on macOS, Windows and Linux).
Both the daemon (`voice.model_loaded`, `voice.model_load_failed`, `voice.model_unloaded` `idle_ms`, `voice.phrase` `transcribe_ms` and `wait_ms`, `voice.ended` `stop_ms`) and the window (`voice: live first word shown ... ms after speech`, `voice: phrase ... shown ... ms after phrase end`, `voice: filled in ... ms after stop`) log timing numbers only, never spoken words.
The frame holds the keyboard while it listens, so ↵, esc and the chord reach it; esc ends the listening before anything else it would do, a ■ beside the box or the small window's close.

### Live words on macOS

On macOS, the desktop app pairs the local dictation engine with Apple's on-device `SFSpeechRecognizer` (`desktop/native/live-speech/`, `desktop/src/main/liveSpeech.ts`) so words appear in grey right as they are spoken and turn normal text colour as each phrase is confirmed:

1. **One audio source and prewarm on focus**: The microphone opens once in the page (`web/src/voice/pcm16.ts`, 10 ms 16 kHz mono PCM16 frames, 160 samples each). When a voice-capable box takes focus (`DeskComposer` `onFocus` via `prewarmVoice`, never at app start), the page sends `voice_model_warm` to this machine's engine (which loads on every system when the model is on disk and skips everything else) and, on macOS, sends `prewarm` once per language so the resident `hide-live-speech` helper and an already-authorized on-device recognizer are warm before 🎤 is pressed (never prompting for permission when unauthorized). During dictation, every frame streams both over WebSocket to `hided` (`voice_audio`) and over Electron IPC (`liveSpeech`, exposed only on macOS across `window.hideHost`, `window.hideAsk` and `window.hideRemote`, each bound to its verified surface sender with a 128 KiB stdin back-pressure cap and a 200-frame helper queue cap) to `hide-live-speech` (`SFSpeechAudioBufferRecognitionRequest`), rather than opening a second microphone stream. One window holds the helper at a time: a second window starting while another owns it receives `unavailable` (`busy`) without disturbing the active window's live words, and destroying, navigating, or crashing (`render-process-gone`) the owning WebContents releases it.
2. **On-device only**: `hide-live-speech` always sets `requiresOnDeviceRecognition = true` and resolves the interface language (`recognitionLanguage` shared with `onDevice.ts`) against macOS's `SFSpeechRecognizer.supportedLocales()` to a supported on-device locale (`LocaleResolver`, never crossing Chinese scripts). Where the Mac has no on-device model for that language, the helper emits `unavailable` (`no_on_device_model`) and sends zero audio to Apple's servers; dictation continues silently with the local engine alone (`···` while speaking).
3. **Long dictations, pause rotation and phrase-confirm sync**: Apple's recognizer finalizes or silently resets its hypothesis after pauses, so the helper keeps earlier unconfirmed words (`TranscriptAccumulator`) and rotates to a fresh recognition task on mid-session `isFinal` or quiet end codes (`1110`, `216`, `301`), stopping live words without ever falling back off-device on a real error or five consecutive quick empty runs, and emitting `unavailable` (`failed`) if the 150-second safety cap hits alongside the engine's two-minute cap. The helper keeps a circular 4-second audio ring buffer (~128 KiB, replaying at most 3 seconds) and numbers every `confirm` and `reset` with a monotonically increasing `epoch` echoed on partials so any in-flight IPC partial from before a WebSocket confirmation or talk reset is dropped. When the local engine confirms a phrase ending at `end_ms` (`voice_phrase`), the helper cuts any provisional tail strictly by Apple's own real `SFTranscriptionSegment` word timings plus the task's replay origin (ignoring Apple's 10 ms synthetic interim placeholder timings so confirmed words never double in grey), discards samples older than `end_ms`, rotates to a fresh recognition request and replays only the retained samples after `end_ms` (and remembers confirmed `end_ms` if confirmation arrives while authorization is pending).
4. **Permission**: `contracts/app-identity.json` declares `NSSpeechRecognitionUsageDescription`, written into `hide.app`'s `Info.plist` and embedded into `Contents/MacOS/hide-live-speech`'s `__TEXT,__info_plist` (verified by `package.mjs` and signed under `me.grab.hide.desktop`). On first use macOS prompts once with that sentence (skipped under `--hide-show-inactive` so automated e2e runs never open a system dialog). A refusal (`permission_denied`) never blocks dictation: the local engine runs as usual and at most one quiet muted line (`live_denied`) is shown once per window.
5. **Display-only**: Live words live only in `VoiceSession.live`; `VoiceFilled` and talk turns take only the local engine's confirmed text, and `esc` clears both.

## Ending

After a stop, the last phrase turns into text, with a small spinner and `마지막 말 글자로 바꾸는 중` in the bar, in under a second on a Mac and later on a processor without a GPU.
The window waits for it 30 seconds with no news, counted once the model is loaded and again from each phrase the engine sends after the stop; past that it cancels the session on the engine, so the next press is not refused as busy, and the line under the box says `마지막 말을 글자로 바꾸지 못했어요. 다시 눌러 주세요.`
Then the words go in at the caret, the words written before kept, with a space where they meet other words, and the caret after them; the inserted words light once in the accent at `--opacity-dictated-fill` (22%, the approved mockup's, stronger than a found message's since it marks a few words), fading over `--motion-quote-found` as `FoundWash` does (`FillWash`, `animate-dictated`).
Nothing is sent: the box holds the words for the person to edit and send.
esc ends it with nothing inserted and the box as it was, while it listens and while the last phrase is still being turned into text.
One recording is at most two minutes: the engine ends it there, the words heard go in, and the line under the box says `2분이 지나 여기까지 글자로 바꿨어요`.
The microphone and the session end on every way out: a stop, a cancel, a refusal, the box going (unmounted; a box dimmed while the cursor is in the screen's other box stays and goes on listening), the window hidden, the small window put away, another machine's screen whose tile goes away (its page is never hidden to itself, so `ws.ts` ends it on the desktop's visibility message), a device unplugged or an audio thread that failed (said as `마이크를 찾지 못했어요`), and the connection lost (`releaseVoiceBox`, `loseVoiceConnection`, the `visibilitychange` listener in `web/src/voice/dictation.ts`).
A window hidden, the small one put away, or another machine's tile gone stops as `다 말했어요` does: what was heard fills the box, unsent, since losing someone's words is worse than a filled box they can clear; esc is the only way to discard them (operator decision 2026-12-18).
One session runs on a computer at a time, whichever window started it.

## The line under the box

Each line is one sentence in the place the box's notice takes, warnings in the warning colour, the rest muted, and a press of the box's words clears a line about an earlier press.
The box's own warning, a send refused, stands over a line that only tells (the model's offer and download); a dictation warning stands over the box's quiet hint.

- The first press with no model: `말로 쓰려면 받아쓰기 모델(약 550 MB)을 이 컴퓨터에 받아요.` with `받기`; the size is the one the engine reports for the model, rounded to ten megabytes as an about-size.
- While it downloads, a thin band under 🎤 fills with its progress and the line reads `받아쓰기 모델 받는 중 42% · 취소`; the box stays usable, and every box's 🎤 shows the band. `취소` stops the download and keeps what arrived, and the line asks to get the model again; the next `받기` resumes.
- A download that failed: `받아쓰기 모델을 받지 못했어요.` with `다시 받기`, or for a disk that could not hold it `받아쓰기 모델을 저장하지 못했어요. 디스크 공간을 비워 주세요.`
- The microphone refused, worded for where it is allowed: macOS's System Settings › Privacy & Security › Microphone, Windows's Settings › Privacy & security › Microphone (microphone access and desktop apps' access), Linux's sound settings, or a browser's site settings.
- No microphone, or one that went away while listening: `마이크를 찾지 못했어요. 마이크를 연결한 뒤 다시 눌러 주세요.` On macOS and Linux a device the system cannot read says this too; on Windows that is how the privacy settings refuse, and it reads as the refusal above.
- The last words not turned into text in time (above): `마지막 말을 글자로 바꾸지 못했어요. 다시 눌러 주세요.`
- A microphone that sends no sound for 15 seconds, which the engine ends the session for: `마이크에서 소리가 들어오지 않아요. 마이크를 확인한 뒤 다시 눌러 주세요.`
- A processor the engine cannot run on (an x86-64 without AVX2, FMA and F16C), said at the first press, before any model is offered: `이 컴퓨터의 프로세서에서는 말로 쓰기를 할 수 없어요.`
- Another window already listening: `다른 창에서 말로 쓰는 중이에요. 그쪽을 끝낸 뒤 다시 눌러 주세요.`
- Speech recognition refused on macOS (muted, not a warning, shown at most once per window while dictation continues normally): `음성 인식이 꺼져 있어 마디마다 글자로 바뀌어요. 시스템 설정 › 개인정보 보호 및 보안 › 음성 인식에서 켤 수 있어요.`

A failure the person cannot act on, a phrase the engine could not transcribe or a request the window got wrong, goes to the log only (`voice:` diagnostics) and leaves the box as it was.

## The microphone on each system

The window records with echo cancellation and noise suppression on, and turns the sound into 16 kHz mono 16-bit 10 ms frames (160 samples) on the audio thread (`web/src/voice/pcm16.worklet.ts`, with the waveform averaging loudness every 100 ms), each sample the mean of the input samples its span covers; frames go to the daemon as binary `voice_audio` frames on the window's own socket (and on macOS to `hide-live-speech` over IPC).
The desktop app lets Hide's own page, the main window's, the small window's and another machine's screen in it, capture sound and nothing more: a request for the camera or the screen, or from any other page, is refused (`desktop/src/main/pagePermissions.ts`).
On macOS the system asks once for the microphone with the sentence `contracts/app-identity.json` gives `NSMicrophoneUsageDescription`, and once for on-device live words with `NSSpeechRecognitionUsageDescription`, both written into the app's Info.plist in place of Electron's own (and `NSSpeechRecognitionUsageDescription` embedded into `Contents/MacOS/hide-live-speech`); since hide.app is the responsible process for the programs its terminals run, the microphone sentence and grant cover a program in a pane that asks for the microphone, and the sentence says so.
On Windows a microphone the privacy settings keep from desktop apps, and on Linux one the system cannot open, shows the refusal line.

## Talk mode

Talk mode is hidden for now (operator decision 2026-12-20, until its speed is good enough; `TALK_OFFERED` in `web/src/voice/talkOffer.ts`): no box offers it, on the desktop or the phone, so no box shows the waveform or the phone's talk button, the chord pressed twice stays one dictation that the second press stops, and 🎤's hint says nothing of it. What follows is how it behaves once it is offered again; its code and its unit tests stay.

The person speaks, Hide sends what they said as they stop, and the bot's answer is read aloud with the system's voice; speaking while it reads stops the reading and listens again.
The bot room's box, a Hide Bot thread's box and the small window of Hide & Peek talk; a box that starts a new thread from a message does not, nor a session's box.
The phone app's bot boxes talk too, with the phone's own recognizer and voice ([On the phone](#on-the-phone)).

### Turning it on and off

The waveform (`AudioLines`) is a quiet icon button just left of send, its hint `대화모드` with `⇧⌘S 두 번` (`TalkButton`); the dictation chord pressed twice does the same, and 🎤 stays where dictation put it.
In talk mode the box's place is the talk bar (`TalkBar`): the state, the waveform of what the microphone hears at the mockup's height, and `대화 끝 esc`; the small window's is the short form, its `끝` alone, with the picked area's chip over it.
The room's head says `· 대화 중` after the bot's name while its box talks (mockup section 3).
The state moves 듣는 중 → 글자로 바꾸는 중 → 답하는 중 → 읽는 중 → 듣는 중 (`talkPhase`): the lime dot breathes while it listens or reads, a spinner stands while it turns words into text or waits for the answer, and the waveform goes quiet then.
답하는 중 is the core's say, not a count this screen keeps: the box's conversation has a turn running, opening or waiting, its finished answer not yet on the page (`useAnswerTurn`), or a send on its way (`busy`), or a turn waits for the box (below); a turn the core took holds it until the conversation first says it answers, an answer lands or the person speaks (`awaiting`), since the turn reaches the snapshot a moment after the core takes it, so no 듣는 중 shows between.
The mockup's row of the four states under the bar is its legend for the cycle, not part of the screen, so it is not built.
The words being spoken stand at the conversation's foot where the message will go (even in an empty bot room or before the first thread in Hide & Peek), the operator's bubble dimmed with `🎤 말하는 중` over them, confirmed phrases in normal text colour and unconfirmed live words in grey on macOS (`TalkSpeakingTurn`); incoming live partials are suppressed while the system voice is reading aloud (`reading !== null`) and reset when reading ends so speaker echo never flashes; the answer being read has `🔊 읽는 중` under it, the small window's `읽는 중 · 말하면 멈춰요` (`ReadingMark`).
Talk ends by `대화 끝`, esc, the chord again (its pair's second press then does nothing, so pressing twice as it began ends it once), or leaving: the room or the thread for another screen (the box unmounted), the window hidden or closed, the small window put away, another machine's screen in the desktop window whose tile goes away (`hideVoice`, which a hidden window and a hidden tile both call, and which also drops a talk still waiting for the model), the connection lost, the microphone gone, or the engine ending the session on a failure (its line says why, as dictation's).
A 🎤 press or a waveform in another box of the same window while a talk runs starts nothing, and the line under that box says `이 창의 다른 입력창이 대화모드예요. 그쪽 대화를 끝낸 뒤 다시 눌러 주세요.`
Each way ends the microphone, the engine's session and the reading, and the normal box comes back as it was before talk, its own words untouched: a spoken turn never was the box's, so nothing heard is left in it.
Picking another area in the small window while talking changes what is picked and the talk goes on; the next turn goes over the area picked then.

### A turn

A turn is one engine session: the person's pause, the engine's end of utterance (1.2 seconds of quiet after speech, `voice_utterance_end`), stops it (`voice_stop`, 글자로 바꾸는 중), and its final is the turn's words.
They go at once as a message, as the person chose talk mode: the box's send with these words alone, none of the box's files, quote or kept files (`SendWay.spoken`); a refusal is said under the bar as a typed send's is, and talk listens again.
A turn the box cannot take at that moment, its last send still on its way or the small window's drag picking another area, waits and is offered again every 0.4 seconds (`HOLD_RETRY_MS`), the bar saying 답하는 중 meanwhile; at most eight wait, and past them the oldest goes, said in the log.
The next turn's session starts at the final, on the microphone that stayed open, so the engine's two-minute cap counts one turn and a talk can last.
A turn the cap ends mid-utterance sends what was heard, and the next turn listens; a pause with no words heard sends nothing.
A turn spoken while the bot is still answering is sent all the same, as typing does then: it waits in the room's line as a typed message would (`DeskQueuedMessage`), with its 🎤 (operator decision 2026-12-19).

### The 🎤 mark

A spoken message is an ordinary message with a small `🎤 말로` over its words (`SpokenMark`), drawn wherever the conversation is: the bot room, a thread, the small window and the phone's conversation, through the one `DeskUserMessage`.
It is a fact of the post, not of the screen, so it outlives a reload: the core keeps it on the post, `DeskItem::User::spoken`, carried by the send (`desk_thread_call` `send.spoken`) through the message waiting in the line (`DeskQueuedMessage::spoken`) to the post its turn places, and on the phone's page (`PhoneItem::User::spoken`, its queue's too).
It is absent for a typed message, and a reader from before it, an older phone or an older Mac's page, reads past it; `다시 시도` on a spoken message sends it again with its 🎤.
An older core refuses a send field it does not know (`DeskThreadSend` takes no unknown field), so a screen sends `spoken` only to a core whose snapshot says it keeps it (`desk.spoken_posts`); to an older core the turn goes unmarked.
The phone's own talk mode sends it behind the same gate, the computer's hello saying `spoken` ([On the phone](#on-the-phone)).

### What is read

The answer is read once it is whole: its post lands only finished, and reading from the first streamed word would read a draft the agent may still change.
Every answer written since the talk started that lands while it is on is read in order, unless the person is speaking right then, when it shows and is not read over them; an older page drawn during the talk (`이전 대화 보기`, a find) and a page that arrived after the start hold only older answers, and none of them is read.
What counts as since the start is taken from the conversation itself (`useTalkAnswers`): what it held when the talk started, or when it first drew a timed post during it, is not an answer, nor is a reply older than the newest of those; the times compared are all the posts' own (`at_ms`), on the clock of the core that wrote them, never this window's, since a device's conversation on this screen, or the computer's on the phone, carries a clock that may be minutes off this one's (review N2 of #4169).
What is read is the answer's plain words, sentence by sentence (`speechParts`): a fenced code block says `코드 생략` and a table `표 생략` once, with or without its outer pipes; inline code is said whole up to 24 characters; a path (two or more separators, a drive, `~` or `.` before it, or a file name at its end) says its file, while a date, a fraction, capitals joined (`TCP/IP`) and two joined words (`and/or`) are read as written; a link says its words or its host, Hide's chips their name (`@project` too), a task's box and inline HTML nothing, and markdown's marks nothing; past 3,000 characters the rest is `나머지는 화면에서 봐 주세요`.
The voice is the system's own through the page's `speechSynthesis`, each sentence in the language of the letters most of it is in (Hangul, kana, Han, else English), so a Korean answer that names files is not read by an English voice; with no voice of that language the system's default reads it, said once in the log.
A system with no voice listed, Linux without a speech service or without a voice installed, reads nothing: talk listens, sends, shows the answer and listens again, and the line under the bar says `이 컴퓨터에 읽어 줄 목소리가 없어서 답은 화면에만 보여요.` ([INSTALL.md, What each system supports](../install/systems.md#what-each-system-supports)).
Linux lists its voices only to a Chromium started with speech-dispatcher, so the desktop app starts with `--enable-speech-dispatcher` there (`desktop/src/main/index.ts`).
A voice that fails, Chromium's `synthesis-failed` on a system with no audio device included, or that does not start the answer within five seconds (`READ_START_MS`, a speech service that never answers), ends the reading: the answer stays shown, the failure goes to the log (`voice: talk reading answer <id> failed: <why>`) and no line under the bar, since the person can do nothing there, and talk listens again; an answer that lands before the page has learned whether it has a voice (up to 1.5 seconds after talk starts) waits for that answer.

### Hearing its own reading

On a laptop's speakers the microphone hears the reading, the engine writes it down, and a naive barge-in would stop the reading by itself.
Echo cancellation is on but cannot be counted on, since the system voice plays outside the page's audio graph.
So a phrase is compared with every sentence of the answers read around when it was said (`isEcho`), since the engine may join several read sentences into one phrase: Latin words and numbers whole but the words every English sentence has (`the`, `is`, `what`), Hangul and CJK letters by neighbouring pairs with the spaces taken out, so the engine's own spacing and punctuation do not matter.
A phrase is judged by when it was said, not by when its text comes: the engine writes a phrase down a second after it on a Mac's GPU, but four to nine seconds after it on a processor without one, and a backlog of phrases may come twenty seconds and more late.
Each phrase carries its audio's span in the session (`voice_phrase` `start_ms` and `end_ms`, counted from the session's first sample, from 300 ms before its first sound to 200 ms after its last), and the window knows when it sent that session's first frame, so it knows when the phrase was said on its own clock (`Said`, `dictation.ts`); the phone's recognizer writes its words as they are said, so they were said as they come.
A phrase is compared with each of the last four answers read (`READINGS_KEPT`) whose reading it overlaps or that ended at most three seconds before it started (`ECHO_GRACE_MS`: the voice's end may come before the speakers fall silent, and the room echoes), however late it arrives; one said before a reading started is never compared with it, and one said after the grace is the person's.
A daemon from before the span sends none: its phrase is taken as said when it comes, so its late echo past the grace goes as the person's, as it did on a processor without a GPU before the span; the page and the daemon ship together, so only a page left open across an update meets one.
A phrase half or more of whose units are in those sentences is the reading heard back and is dropped, said in the log by its length, never its words; anything else is the person, and stops the reading.
A short phrase, fewer than six units counting every word or fewer than three once the common words are left out, says little by a share, so it is judged by what it is.
Said while the voice read it is the echo when it stands whole in what is read or more than half of its units are there, since the engine may spell one word another way (`세 개예요` for `3개예요`); a phrase of common words alone (`what is it`, `no`) is the echo only when it stands whole.
So a short interjection over the reading that reuses the answer's words (`설치 됐어?`, `첫 번째 걸로`) is dropped, and logged: a phrase mostly made of what is being read is taken for it.
Said after the reading ended, within the grace, a short phrase is the echo only when it ends one of the sentences just read, the last words the speakers let out as the voice stopped (`네, 맞아요.`, `완료했어요.`, `Done`), so the talk never sends the bot its own words; a short reply quoting a choice from the middle (`B안`), or reusing the answer's words then, is the person's.
The gap that stays: a short closing the engine spells differently from the text (`3개예요` read, `세 개예요` written) after the end is not its end letter for letter, and is taken for the person's.
The unit tests hold this on transcripts modelled on Whisper's, a slow machine's backlog among them (three of the reading's sentences written down 12 to 20 seconds after it, then the person's reply that reuses its words); a real room with speakers is not proven live.

### One session per machine

Talk rides dictation's one controller and the engine's one session per machine (`dictation.ts`, a session's `mode`): dictation and talk never run at once, a dictation press during a talk changes nothing, and a talk asked while another window listens is refused as dictation is (`다른 창에서 말로 쓰는 중이에요`).

## On the phone

The iOS and the Android app dictate in a bot's boxes, an agent's reply field over its conversation and its Views, and the start sheet, and talk in a bot's boxes, its conversation's and a thread's, with the phone's own speech recognition and the phone's own voice (approved mockup section 4, operator 2026-12-18; an agent's boxes, operator 2026-12-24).
A dictation is heard twice (operator, 2026-12-26): the phone's recognizer writes the words while the person speaks, and the open computer's engine, the one its windows dictate with, hears the same sound and writes the words that go in the box ([Who writes the words](#who-writes-the-words)).
The sound goes only to the person's own computer, inside the phone's encrypted session, and the computer drops it once it is text; a talk's sound stays with the phone's recognizer, whose words go as an ordinary message.
The hosted site in a phone's browser, and an app built before this, draw no 🎤, since only the app has the recognizer (`appSpeechAvailable`, the `HideSpeech` plugin); a card's answer, a new thread started from a message, an agent's reply and the start sheet do not talk, as on the computer.

### Who writes the words

| | While speaking | In the box after ✓ |
| --- | --- | --- |
| The computer hears | the phone's words | the computer's, or the phone's when the computer's are not there 1.5 seconds after ✓ |
| The computer is off, too old, busy with another dictation or has no model | the phone's words | the phone's words |
| The phone's recognizer cannot run (refused, no such language, no speech data) or cannot share the microphone | the computer's phrases, each after its pause | the computer's words, waited for up to 15 seconds |

The page asks the computer at the press, holds the sound until it answers, and sends it a quarter of a second at a time (`computerVoice.ts`; the frames and their pace are in [sessions.md, The sound a phone dictates](../relay-protocol/sessions.md#the-sound-a-phone-dictates)), so little is left to send at ✓.
A box that takes the keyboard has the computer load its model (`voice_model_warm`).
The computer is offered the sound only when its `hello` says `dictation: true`.
A computer that refuses, is late or goes away changes nothing on the screen while the phone has words of its own; where it was the only one hearing, what it heard fills the box and the line says the last words were not turned into text.
A phone never downloads the computer's model: the first press of 🎤 on that computer does.
Over an LTE link a recording's last words came back 0.6 to 1.3 seconds after its end, 0.12 of it the road (operator's iPhone through the relay, 2026-12-26), which is where the 1.5 seconds come from.

On an iPhone one microphone tap feeds both.
From iOS 26 its words come from the system's newer recognition (`LongDictation`, `SpeechAnalyzer`), one run however long the dictation, whose settled sentences never change again.
Apple's older recognizer starts its text over after a pause and so keeps only what was said after the last one (reproduced on macOS 15 with a three-sentence recording, 2026-12-26); it writes the words on an iPhone before iOS 26, in a talk, and until the newer model for the language is on the phone.
The app asks the system for that model once, at the first dictation that finds it missing and only on a network that is not metered; the system keeps it for every app.
The newer recognition writes a little behind the speech (its first word at about 1.2 seconds on a Mac, the older one's at 0.6 to 0.8) and settles its last words within 0.1 seconds of the end.
On Android the phone's own recognizer reads a sound the app gives it from Android 13, so there the app holds the microphone (`PhoneSound`) and both hear it; before that, and where only the phone's recognition service can write the language, the recognizer holds the microphone, so the computer hears alone once it took the session within a second, and otherwise the phone does.

### The plugin

`HideSpeech` is the apps' own plugin, Swift in `HideShell` and Java in the Android app, with the same calls on both: `abilities` (whether one microphone feeds the phone's recognizer and the computer at once), `start` (asks for the permissions on the first press, then listens in the page's language, for the phone, the computer or both, `hears`), `stop` (answers the last words), `cancel`, `speak` and `stopSpeaking` (the phone's voice, one sentence at a time) and `voices`; it sends `heard` (the session's whole transcript each time the recognizer revises it), `level` (the loudness, ten times a second), `sound` (the microphone's sound while the computer hears, the last one marked), `wordless` (the recognizer gave up and the computer hears on), and `ended` (the session stopped by itself, with why and what it heard).
It is a local plugin and not an established one, for two reasons: the apps link no npm plugin and expose a fixed list of plugins to the page ([ADR 0060](../adr/0060-ios-app-host.md), [ADR 0061](../adr/0061-android-app-host.md), `mobile/scripts/check-versions.mjs`), and the established pair (`@capacitor-community/speech-recognition` with `@capacitor-community/text-to-speech`) cannot share iOS's one audio session: the voice plugin sets only the `ambient` or `playback` category, which cuts the microphone talk mode keeps open while it reads.
One plugin owns both sides: on iOS one `playAndRecord` session (`defaultToSpeaker`), `SpeechAnalyzer` or `SFSpeechRecognizer` ([Who writes the words](#who-writes-the-words)) and `AVSpeechSynthesizer`; on Android `SpeechRecognizer` with partial results and `TextToSpeech`, since Android's web view has no `speechSynthesis`.
The recognizer ends a run by itself at its own limit (iOS) or, where it holds the microphone, at a pause (Android); the plugin starts the next run at once and keeps what the last one wrote, so a session lasts until the page ends it (`SpeechRuns`, one per system, each with its unit tests). From Android 13 a dictation's run reads the app's own sound as one segmented session, so a pause ends neither the run nor a word; before that some recognizers sound a short tone as a run starts.
Five runs in a row that end within a second with nothing written end the session (`failed`, said in the log) rather than spin, and an Android recognizer still busy with the last run (`ERROR_RECOGNIZER_BUSY`, `ERROR_CLIENT`) gets one more try 0.3 seconds later.
A headset or AirPods coming or going mid-session stops iOS's audio engine by itself, so the session ends as an interruption does; each session has its own engine.
Once nothing listens or reads, iOS's audio session is released and its category goes back to the app's default; Android's voice is read as an assistant's speech with transient audio focus, so music is lowered under it; only a lasting loss of the audio stops it, since talk's own recognizer takes the audio for a moment at each run while it listens over the reading, and a call ends talk through the app's pause. Its service is bound only on the first reading.
The language is the interface's, in the phone's own region of it where the phone lists one (`en-GB`), else the language's usual one (`ko-KR`, `en-US`, `ja-JP`, `zh-CN`) (`recognitionLanguage`).
In the page the plugin takes the engine's place in the one voice controller (`setOwnVoice`, `onDevice.ts`): the same store, the same lines and the same talk hooks, so talk's decisions (`talk.ts`), its echo test (`echo.ts`) and its reading (`readAloud`, over the plugin's voice as its `SpeechHost`) are the computer's, unchanged.

### Dictation

🎤 stands in the box after the field and before send, a round touch target; it presses as on the computer.
The start sheet's words stay bare: the words heard stand in their place, the listening row in the line's under them, and the files attached stay between.
The first press asks the system's own questions: iOS asks for the microphone, then for speech recognition, each with the app's sentence (`NSMicrophoneUsageDescription`, `NSSpeechRecognitionUsageDescription`, in English and Korean, the languages the app ships); Android asks for the microphone (`RECORD_AUDIO`), and, after a dictation whose language had no speech data on the phone, its system offers that data once.
While it listens the box shows the words as the phone writes them, word by word, the last word muted while the phone may still correct it (`VoiceWords`, the session's `tentative`), and under them ✕, the lime dot, the waveform, the time and a round lime ✓ (`VoiceBar size="phone"`).
✓, or 🎤 again, waits for the last words ([Who writes the words](#who-writes-the-words); up to three seconds for the phone's own) and puts them after what the box held, with a space between, unsent; ✕ ends it with nothing put in. The two-minute cap and its line are the computer's.
The app leaving the screen, the screen locking or a call taking the audio ends it as the window hidden does on the computer: what was heard goes into the box at once, unsent.

### Talk mode

The waveform stands in send's place while the box holds nothing to send, and send comes back as soon as it does.
Talk mode is a sheet over the dimmed conversation, as drawn: the lime orb, its ring breathing while it listens or reads and a spinner in its core while it waits, the state in the computer's four words (`듣는 중`, `글자로 바꾸는 중`, `답하는 중`, `읽는 중`), `말하면 멈추고 들어요`, `앱을 닫거나 화면이 꺼지면 대화도 끝나요` and `대화 끝` (`TalkSheet`), with the line the box would show under the note; a press on the dim ends the talk too.
The waveform is offered only while the box can send (connected, an agent picked).
The phone's recognizer says nothing at a pause, so a turn ends after 1.2 seconds with no new word (`PAUSE_MS`, the engine's end of utterance); its words go as the box's message alone, marked spoken to a computer whose hello says `spoken`, and the next turn listens.
The answer is read with the phone's voice, as the computer reads with its own, and talk mode works only while the app is on the screen: the app going to the background or the screen locking ends it with nothing sent, since iOS and Android stop an app's microphone there.
A turn waits while the phone's last send is still on its way, as the computer's does (`talkBot` answers `later`).

### Speaking over the reading

The recognizer keeps listening while the phone reads, on both systems.
Until the person speaks, what it hears is judged by talk's own echo test, as said the moment it comes; the reading heard back is dropped and its words are cut from the front of the turn (`echoWords`), and the first words that are not the reading stop it and make the turn the person's.
On iOS the session turns the input's echo cancellation on for talk mode (`setVoiceProcessingEnabled`), so the reading mostly does not reach the recognizer; on Android the echo test alone keeps the reading out.
If a system stopped the recognizer while its voice speaks, the recognizer's `ended` ends the talk and says why; neither system was tried on a real phone's speakers, and the iOS 26 simulator cannot run Apple's recognizer at all (its speech model is a disk image the simulator does not open), so barge-in is held by the web tests alone.

### The lines under the box

The line takes the place the box's notice takes, as on the computer, a warning in the warning colour:

- The microphone refused: `Hide의 마이크가 꺼져 있어요. 설정 › Hide에서 마이크를 켜 주세요.` on iOS, `설정 › 애플리케이션 › Hide › 권한` on Android.
- Speech recognition refused (iOS): `Hide의 음성 인식이 꺼져 있어요. 설정 › Hide에서 음성 인식을 켜 주세요.`
- No recognizer for the language on this phone, none at all, or one that failed before it wrote a first word: `이 폰은 이 언어의 말을 글자로 바꾸지 못해요.`
- A recognizer that needs the network and has none: `이 폰의 받아쓰기는 인터넷이 필요해요. 연결한 뒤 다시 눌러 주세요.`
- Only telling, in the muted colour, while it listens and after a session that left the phone (`left_device`), on the talk sheet too, which covers the box: a phone whose recognition does not run on the phone, `이 iPhone은 기기 안에서 받아쓰지 못해서 Apple 음성 인식이 소리를 들어요.` (Android: `폰의 음성 인식 서비스가`).

Where the sound goes, plainly: the plugin asks for recognition on the phone (`requiresOnDeviceRecognition` on an iPhone that supports it for the language, Android 12's on-device recognizer where the phone has one).
Where the phone cannot, Apple's speech recognition (iOS) or the phone's recognition service, often Google's (Android), hears the sound over the network, and the line above says so from the start of the session.
A session never moves off the phone while the person speaks: when the phone's own recognition fails before it wrote a first word, the session ends (`left_device`) and says so, and that language goes to the system's service from the next press on, for as long as the app runs.
A failure the person cannot act on goes to the log only (`voice: phone ...`).

### The phone's send

The phone's `bot_thread` send takes an optional `spoken` (`hided/src/mobile/bots.rs`), which hided passes to the core's send, and the hello says `spoken` from this build on (`hided/src/mobile/phone.rs`); an older computer refuses an unknown field, so the phone marks a turn only when its hello said so, and the turn goes unmarked otherwise. It is an addition, so `PHONE_PROTOCOL` stays.
The store apps carry this only from their next release, which follows the desktop's.

