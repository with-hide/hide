# 0069. Dictation on this machine

- Status: Accepted
- Date: 2026-12-18
- Code: `hide-voice/`, `hided/src/voice.rs`, `hided/src/voice/`, `hide-kit/src/https.rs`, `.cargo/config.toml`

## Context

The operator talks into Hide's one input box (a bot room, a thread, the Hide & Peek small window) and the words appear phrase by phrase, each a moment after the person pauses; sending stays theirs.
Talk mode, which sends on its own once the person stops talking, needs the same text and a signal that the person stopped.
The operator chose local Whisper on every system (2026-12-18): audio never leaves the machine and is dropped once transcribed, and macOS, Windows and Linux work alike.
The phone is a later step and does not use this engine.

## Decision

### The crate

`hide-voice` runs Whisper (whisper.cpp 1.8.3 through whisper-rs 0.16) inside `hided`; the C++ build stays in that one crate, through `whisper-rs-sys`.
It uses Metal on macOS and the processor on Windows and Linux.
whisper.cpp builds for the machine that compiles it unless told otherwise, so `.cargo/config.toml` sets `GGML_NATIVE=OFF` for every build: on x86-64 the code then asks for AVX2, FMA and F16C, and `hide_voice::cpu_supported` refuses a session on a processor without them (`cpu_unsupported`) rather than let the daemon crash on its first phrase.
What a build machine needs is in [docs/build/voice.md](../build/voice.md).

### The model

Dictation uses one model, Whisper large-v3-turbo quantized to 5 bits (`ggml-large-v3-turbo-q5_0.bin`, 574,041,195 bytes), from whisper.cpp's model repository at a fixed revision with its SHA-256 pinned (`hide_voice::model::DICTATION`).
It is kept in `~/.hide/cache/voice-models` (`hide_kit::layout::voice_models`) and is downloaded only when a window asks (`voice_model_download`, the first press of the microphone), never with the app; a model already there is used without asking.
The download writes `<name>.part`, reports each whole percent, and on a network failure keeps what arrived so the next request asks for the rest (HTTP Range); a server that ignores the range starts the file over.
The part file becomes the model only once its size and SHA-256 match, by a rename, so a file at the model's name is always a checked one; bytes that do not match are removed.
The first use in each daemon reads the whole file again and checks its SHA-256, so a file changed on disk since is removed and reads as missing, never loaded.
One download runs at a time: within the daemon by the model's state, and across this account's daemons by `download.lock`, after which a daemon that waited finds the model in place.
The HTTPS client is the one the device kit cache downloads with (`hide_kit::https::agent`): a wait for bytes longer than 30 seconds fails the download, however long a download that keeps arriving takes.
`HIDE_TEST_VOICE_MODEL` (`hided::env`, test-only) names an existing model file by its absolute path, which dictation then runs as it is: ready at once, never downloaded and never checked, so a runtime test or an isolated candidate dictates with a small model; a relative path or a missing file stops the daemon at start, as the other test-only keys do.

### Phrases and the end of an utterance

A small energy detector (`hide-voice/src/vad.rs`) splits the stream: each 20 ms frame is speech when it stands about 10 dB above the room's floor, the quietest frame of the last two seconds, and above a fixed minimum.
A pause of 500 ms ends a phrase (`PHRASE_PAUSE_MS`), which goes to the engine at once, so its text follows the pause by about half a second plus the time to transcribe it.
Silence of 1.2 s after speech is the end of an utterance (`UTTERANCE_PAUSE_MS`), sent after the phrase before it, for talk mode to send on.
A phrase is cut at 25 seconds even while the person goes on, inside Whisper's 30-second window, and a sound shorter than 160 ms of speech is no phrase.
whisper.cpp's own voice detector was not used: it needs a second model file and reads a whole recording at once.

### Sessions and the engine

One session runs per machine, whichever window started it; a second start is refused `busy`.
A session belongs to the connection that started it (`hided/src/voice.rs`, `Connection`): `voice_stop` transcribes what is left and ends it with the phrases joined, `voice_cancel` ends it with nothing more, and the connection's close cancels it, since dropping a `hide_voice::Session` is its cancel.
A cancel stops a phrase being transcribed through whisper.cpp's abort callback.
Two minutes of audio end a session (`MAX_RECORDING_MS`): it transcribes what it heard and its final says `capped`, and audio after that is dropped.
Transcription runs on one engine thread, never on a socket's task and never under the core's `Mutex<Runtime>`; the core never hears of dictation.
The engine thread starts with the machine's first session and owns the loaded model; it frees the machine's session before it sends a session's last frame, so a window may start again on that news.
The model stays loaded while dictation is in use and is dropped, with the thread, five minutes after the last session ended (`IDLE_UNLOAD`).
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
A processor without AVX2 cannot dictate, which `docs/INSTALL.md`, What each system supports, says.
