# Dictation in a message box

- Code: `web/src/voice/`, `web/src/components/desk/voice-parts.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/components/desk/caret-line.ts`, `web/src/DeskTalk.tsx`, `web/src/ask/AskApp.tsx`, `web/src/actions.ts`, `web/src/ws.ts`, `web/src/shortcuts.ts`, `web/src/i18n/resources/voice.ts`, `web/src/gallery/voiceScene.ts`, `desktop/src/main/pagePermissions.ts`, `desktop/src/main/host.ts`, `desktop/src/main/remoteScreens.ts`, `desktop/scripts/package.mjs`, `contracts/app-identity.json`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)
- Engine: `hide-voice/`, `hided/src/voice.rs`, the wire in `contracts/hided-ws.schema.json` (`voice`), and [ADR 0069](../adr/0069-dictation-on-this-machine.md)

## What it does

A person speaks into the message box and the box fills with the words; sending stays theirs.
The bot room's box, a Hide Bot thread's box and the small window of Hide & Peek dictate, all through the one `DeskComposer` with a dictation key (`voice`); a session's box and the phone's box do not yet.
The sound goes to the Hide that serves the window, which turns it into text on that computer and keeps none of it ([ADR 0069](../adr/0069-dictation-on-this-machine.md)): another machine's screen in the desktop window dictates on the machine whose window has the microphone, and the words go where the box sends.

## The button and the chord

🎤 is a quiet icon button right after 📎 in the box's bar (in the small window after its `앱 붙이기` icon and 📎), and the bar's first control in a box with neither; in the one-line box it stands before send (`VoiceButton`).
Hovering it says `말로 쓰기` with the chord the registry gives on this system: `⇧⌘S` on macOS, `Alt+Shift+S` on Windows and Linux by the rule, since `Ctrl+Shift+S` is Save file's there ([navigation.md](navigation.md#keyboard-shortcuts-per-system)).
The chord is the registry's `voice_input`, listed in Settings › Shortcuts and rebound there, and answered only by the box that holds the keyboard (`passthrough: "message_box"`): the window never runs it and the app menu carries no accelerator for it, so in a terminal the keys reach the program as before.
While an input method composes (a Hangul syllable not yet finished), the chord is the input method's and does nothing, as every chord of the registry does then (`composingKey`), so the syllable stays whole; the chord pressed after the composition listens.
The small window reads the desktop app's stored chord, as the main window does.
The approved mockup's second ⇧⌘Space press to start listening in the small window is superseded by ⇧⌘S in every box (operator, 2026-12-18), so it is not built.
A page that cannot record (no secure page, no media or worklet interface) draws no 🎤.

## Listening

A press, or the chord, starts listening in that box; the same press or chord again, ↵, or `다 말했어요 ↵` ends it.
The microphone opens first, and the session starts on this computer's engine only once it is open, so a system's consent prompt left standing holds nothing there; a cancel or a refusal while it opens starts nothing at all.
A press made while the window's connection is down does nothing, and a press that waits for the model's first state stops waiting after ten seconds with no answer: neither starts the microphone later.
While it listens, the box shows the words heard so far in place of what was written (which stays, hidden, with its caret): each finished phrase solid, then three dots breathing one after another for the phrase being spoken (`VoiceWords`).
The bar under it is a lime dot breathing on the working dot's motion, a small waveform of the sound's loudness, the elapsed time, `취소 esc`, and the lime `다 말했어요 ↵` at its end (`VoiceBar`); the one-line box draws the dot, the words and the stop as `✓ ↵`.
A phrase appears when the person pauses, about half a second to a second after it was said, since the engine transcribes phrase by phrase.
The first session after Hide starts waits for the model to load, 5 to 13 seconds, while the sound is already taken: the box listens as usual and the line under it says `받아쓰기 준비 중 · 처음 한 번만 걸려요` until the model is ready.
The frame holds the keyboard while it listens, so ↵, esc and the chord reach it; esc ends the listening before anything else it would do, a ■ beside the box or the small window's close.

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

A failure the person cannot act on, a phrase the engine could not transcribe or a request the window got wrong, goes to the log only (`voice:` diagnostics) and leaves the box as it was.

## The microphone on each system

The window records with echo cancellation and noise suppression on, and turns the sound into 16 kHz mono 16-bit frames of a tenth of a second on the audio thread (`web/src/voice/pcm16.worklet.ts`), each sample the mean of the input samples its span covers; frames go to the daemon as binary `voice_audio` frames on the window's own socket.
The desktop app lets Hide's own page, the main window's, the small window's and another machine's screen in it, capture sound and nothing more: a request for the camera or the screen, or from any other page, is refused (`desktop/src/main/pagePermissions.ts`).
On macOS the system asks once, with the sentence `contracts/app-identity.json` gives `NSMicrophoneUsageDescription`, which the package writes into the app's Info.plist in place of Electron's own; since hide.app is the responsible process for the programs its terminals run, the same sentence and grant cover a program in a pane that asks for the microphone, and the sentence says so.
On Windows a microphone the privacy settings keep from desktop apps, and on Linux one the system cannot open, shows the refusal line.
