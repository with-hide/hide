# 0069. Dictation on this machine

- Status: Accepted
- Date: 2026-12-18
- Code: `hide-voice/`, `vendor/whisper-rs-sys/`, `hided/src/voice.rs`, `hided/src/voice/`, `hided/tests/it/voice.rs`, `hide-kit/src/https.rs`, `.github/workflows/voice-engine.yml`

## Context

The operator talks into Hide's one input box (a bot room, a thread, the Hide & Peek small window) and the words appear phrase by phrase, each a moment after the person pauses; sending stays theirs.
Talk mode, which sends on its own once the person stops talking, needs the same text and a signal that the person stopped.
The operator chose local Whisper on every system (2026-12-18): audio never leaves the machine and is dropped once transcribed, and macOS, Windows and Linux work alike.
The phone is a later step and does not use this engine.

## Decision

### The crate

`hide-voice` runs Whisper (whisper.cpp 1.8.3 through whisper-rs 0.16) inside `hided`; the C++ build stays in that one crate, through `whisper-rs-sys`, which `vendor/whisper-rs-sys` patches so that its build adds only the folders holding a library to the library path, not its whole CMake tree, which on Windows made every test binary's `PATH` too long for `cmd.exe` (its `PATCHES.md`).
It uses Metal on macOS and the processor on Windows and Linux.
whisper.cpp builds for the machine that compiles it unless told otherwise, so `scripts/verify-cargo.sh`, which every build goes through, sets `GGML_NATIVE=OFF` and names the x86-64 baseline in full (SSE4.2, AVX, AVX2, BMI2, FMA and F16C), which whisper.cpp's own defaults would turn off under `SOURCE_DATE_EPOCH` or a cross build; A test holds every cargo run of CI and packaging to that script, and `hide-voice/build.rs` refuses a package's build the settings did not reach; a developer's own `cargo` run builds for that machine, with a warning.
`hide_voice::cpu_supported` checks the same instructions and refuses a processor without them (`cpu_unsupported`), at a start and at a model read or download, so such a machine is never offered the download and the daemon never crashes on a first phrase.
What a build machine needs is in [docs/build/voice.md](../build/voice.md).

### The model

Dictation uses one model, Whisper large-v3-turbo quantized to 5 bits (`ggml-large-v3-turbo-q5_0.bin`, 574,041,195 bytes), from whisper.cpp's model repository at a fixed revision with its SHA-256 pinned (`hide_voice::model::DICTATION`).
It is kept in `~/.hide/cache/voice-models` (`hide_kit::layout::voice_models`) and is downloaded only when a window asks (`voice_model_download`, the first press of the microphone), never with the app; a model already there is used without asking.
The download writes `<name>.part`, reports each whole percent, and on a network failure keeps what arrived so the next request asks for the rest (HTTP Range); a server that ignores the range starts the file over.
The part file becomes the model only once its size and SHA-256 match, by a rename, so a file at the model's name is always a checked one; bytes that do not match are removed.
The first use in each daemon reads the whole file again and checks its SHA-256, so a file changed on disk since is removed and reads as missing, never loaded.
A window may stop a download under way (`voice_model_download_cancel`): what arrived is kept for the next download to resume from, and the model reads `missing` once the download saw the stop, checked between its reads and while it waits for another daemon; a download asked for again before then goes on.
One download runs at a time: within the daemon by the model's state, and across this account's daemons by `download.lock`, after which a daemon that waited finds the model in place.
A daemon waits at most an hour for another daemon's download of the model before it reports the network.
The HTTPS client is the one the device kit cache downloads with (`hide_kit::https::agent`): a wait for bytes longer than 30 seconds fails the download, however long a download that keeps arriving takes.
`HIDE_TEST_VOICE_MODEL` (`hided::env`, test-only) names an existing model file by its absolute path, which dictation then runs as it is: ready at once, never downloaded and never checked, so a runtime test or an isolated candidate dictates with a small model; it turns the SHA-256 pin off, so it is read only under a fixture HOME, as the build overrides are, a relative path or a missing file stops the daemon at start, and a daemon that uses one logs `voice.test_model` with its path.

### Phrases and the end of an utterance

A small energy detector (`hide-voice/src/vad.rs`) splits the stream: each 20 ms frame is speech when it stands about 10 dB above the room's floor, the quietest frame of the last two seconds, and above a fixed minimum.
A pause of 500 ms ends a phrase (`PHRASE_PAUSE_MS`), which goes to the engine at once, so its text follows the pause by about half a second plus the time to transcribe it.
Silence of 1.2 s after speech is the end of an utterance (`UTTERANCE_PAUSE_MS`), sent after the phrase before it, for talk mode to send on.
Talk mode ends each turn's session there (`voice_stop`) and starts the next at its final, on the window's open microphone, so the two-minute cap counts one turn of a talk that goes on ([voice-input.md, Talk mode](../ui-behavior/voice-input.md#talk-mode)).
A phrase is cut at 25 seconds even while the person goes on, inside Whisper's 30-second window, and a sound shorter than 160 ms of speech is no phrase.
whisper.cpp's own voice detector was not used: it needs a second model file and reads a whole recording at once.

### Sessions and the engine

One session runs per machine, whichever window started it; a second start is refused `busy`.
Each engine thread has its own number in the machine's slot: an engine that ends gives its place up only while the slot still names it, and one that ends idle frees its model and its place under one hold of the slot's lock, so a start that comes meanwhile waits for the free and two models never live at once.
A session belongs to the connection that started it (`hided/src/voice.rs`, `Connection`) until its last frame: `voice_stop` transcribes what is left and ends it with the phrases joined, `voice_cancel` ends it with nothing more, after a stop too, and the connection's close cancels it, since dropping a `hide_voice::Session` is its cancel.
The connection numbers its sessions and drops a result of a session it let go, so a phrase read just before a cancel never reaches the window after it.
A cancel, and the service's end, stop a phrase being transcribed through whisper.cpp's abort callback.
Two minutes of audio end a session (`MAX_RECORDING_MS`): it transcribes what it heard and its final says `capped`, and audio after that is dropped.
The clock bounds a session too, so a window that stops sending never holds the machine's one session and the model: 15 seconds without audio end it with `audio_stalled` (`AUDIO_STALL`), and two and a half minutes since its start end it as the cap does.
Transcription runs on one engine thread, never on a socket's task and never under the core's `Mutex<Runtime>`; the core never hears of dictation.
The engine thread starts with the machine's first session and owns the loaded model; it frees the machine's session before it sends a session's last frame, so a window may start again on that news.
The model stays loaded while dictation is in use and is dropped, with the thread, five minutes after the last session ended (`IDLE_UNLOAD`).
A session that starts on an unloaded model waits for the load (the SHA-256 read, and on a Mac the GPU's first shader build, 5 to 13 seconds on the Mac mini the first time); the model reads `loading` meanwhile and `ready` after, so a window says so rather than guess from the delay, and the session takes its audio all the while.
Audio lives only in memory: a phrase's samples are dropped once it is transcribed, and nothing of it is written to disk or to the log, which names a session by its id and how it ended.
The engine waits for room when a connection has 32 results unsent, so a slow socket slows the engine rather than piling results up.

### Language

A session takes the language spoken as a hint (`voice_start` `language`) or detects it per phrase when it is null.
A Korean recording with English words in it (`hide-voice/tests/fixtures/korean-english.wav`) read the same both ways, on the small model and on the dictation model, and the dictation model kept `Windows` in Latin letters either way; detection cost a second encoder pass, about one more second a phrase on the Mac mini's GPU (2026-12-18).
So the window passes the interface language as the hint, and null only when the person chose detection.

### The wire

The kinds, frames and reasons are in `contracts/hided-ws.schema.json` under `voice`, and `hided/src/voice/tests.rs` checks every frame the daemon sends against them.
Audio goes as binary frames framed like an attachment's (a 4-byte header length, the header JSON `{type: "voice_audio", session}`, then 16 kHz mono 16-bit little-endian samples), at most 64 KiB each.
Only a window of this machine sends the voice kinds (class `OwnWindow`).
The machine whose window has the microphone transcribes: a desktop showing another machine's view answers that view's voice frames on its own daemon (`remote_screen::join_view`) instead of passing them to the host, and a pane or bot on a connected device changes nothing, since the window's own daemon serves it.

## Consequences

Every build of `hided` compiles whisper.cpp, which adds cmake, a C++ compiler and libclang to what a build machine needs, and a few minutes to a clean build.
whisper.cpp runs in the daemon's process, so a fault inside it ends the daemon; a separate process for the engine would contain that at the cost of moving audio between processes, and is the step to take if it happens.
On Windows and Linux large-v3-turbo runs on the processor, so a phrase comes out later than on a Mac's GPU; a GPU there (CUDA or Vulkan) is a later change of the crate's features.
The real engine is read by `.github/workflows/voice-engine.yml`, which runs the ignored real-model test on Linux, Windows and macOS weekly, on demand and for a pull request that changes `hide-voice/` or `scripts/verify-cargo.sh`, outside `verify`, with the small model cached; the pull-request lanes run every other test with a stand-in engine.
A processor without AVX2 cannot dictate, which `docs/INSTALL.md`, What each system supports, says.
