# 0069. Dictation on this machine

- Status: Accepted
- Date: 2026-12-18
- Code: `hide-voice/`, `vendor/whisper-rs-sys/`, `hided/src/voice.rs`, `hided/src/voice/`, `hided/src/mobile/dictation.rs`, `hided/tests/it/voice.rs`, `hide-tls/src/https.rs`, `.github/workflows/voice-engine.yml`

## Context

The operator talks into Hide's one input box (a bot room, a thread, the Hide & Peek small window) and the words appear phrase by phrase, each a moment after the person pauses; sending stays theirs.
Talk mode, which sends on its own once the person stops talking, needs the same text and a signal that the person stopped.
The operator chose local Whisper on every system (2026-12-18): audio never leaves the machine and is dropped once transcribed, and macOS, Windows and Linux work alike.
A phone's dictation came later (2026-12-26): the phone's own recognizer shows the words while the person speaks, and this engine, on the computer the phone has open, writes the ones that go in the box.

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
The HTTPS client is the one the device kit cache downloads with (`hide_tls::https::download_agent`): a wait for bytes longer than 30 seconds fails the download, however long a download that keeps arriving takes.
`HIDE_TEST_VOICE_MODEL` (`hided::env`, test-only) names an existing model file by its absolute path, which dictation then runs as it is: ready at once, never downloaded and never checked, so a runtime test or an isolated candidate dictates with a small model; it turns the SHA-256 pin off, so it is read only under a fixture HOME, as the build overrides are, a relative path or a missing file stops the daemon at start, and a daemon that uses one logs `voice.test_model` with its path.

### Phrases and the end of an utterance

A small energy detector (`hide-voice/src/vad.rs`) splits the stream: each 20 ms frame is speech when it stands about 10 dB above the room's floor, the quietest frame of the last two seconds, and above a fixed minimum.
A pause of 360 ms ends a phrase (`PHRASE_PAUSE_MS`), which goes to the engine at once, so its text follows the pause by 360 ms plus the time to transcribe it while keeping intra-word stop closures (20 to 60 ms) and short 300 ms hesitations intact.
Silence of 1.2 s after speech is the end of an utterance (`UTTERANCE_PAUSE_MS`), sent after the phrase before it, for talk mode to send on.
Talk mode ends each turn's session there (`voice_stop`) and starts the next at its final, on the window's open microphone, so the two-minute cap counts one turn of a talk that goes on ([voice-input.md, Talk mode](../ui-behavior/voice-input.md#talk-mode)).
A phrase is cut at 25 seconds even while the person goes on, inside Whisper's 30-second window, and a sound shorter than 160 ms of speech is no phrase.
whisper.cpp's own voice detector was not used: it needs a second model file and reads a whole recording at once.

### Sessions and the engine

One session runs per machine, whichever window started it; a second start is refused `busy`.
Each engine thread has its own number in the machine's slot: an engine that ends on a panic gives its place up only while the slot still names it.
A session belongs to the connection that started it (`hided/src/voice.rs`, `Connection`) until its last frame: `voice_stop` transcribes what is left and ends it with the phrases joined, `voice_cancel` ends it with nothing more, after a stop too, and the connection's close cancels it, since dropping a `hide_voice::Session` is its cancel.
The connection numbers its sessions and drops a result of a session it let go, so a phrase read just before a cancel never reaches the window after it.
A cancel, and the service's end, stop a phrase being transcribed through whisper.cpp's abort callback.
Two minutes of audio end a session (`MAX_RECORDING_MS`): it transcribes what it heard and its final says `capped`, and audio after that is dropped.
The clock bounds a session too, so a window that stops sending never holds the machine's one session and the model: 15 seconds without audio end it with `audio_stalled` (`AUDIO_STALL`), and two and a half minutes since its start end it as the cap does.
Transcription runs on one engine thread, never on a socket's task and never under the core's `Mutex<Runtime>`; the core never hears what was said, only that a session's words came out, which it counts once a day as `hide_feature_used:voice` (`Dictation::used`).
The engine thread starts with the machine's first warm-up or session and owns the loaded model; it frees the machine's session before it sends a session's last frame, so a window may start again on that news.
Once loaded, the engine thread keeps the model in memory across sessions and warm-ups (blocking on a condvar with zero CPU while idle) and drops it outside the slot lock after 45 minutes (`IDLE_UNLOAD`, `hide-voice/src/engine.rs`) with no active session or warm-up, as well as when the service or daemon ends (`stop_at_exit` before Metal teardown).
45 minutes is one engine constant across macOS, Windows and Linux (no platform branch; `std::time::Instant` counts awake time on macOS and Linux and includes system sleep on Windows, which is acceptable for an idle memory release): it covers a typical 5–30 minute coding or agent turn without churning the 574 MB load while returning memory after a meeting, break, or shift away from dictation.
Dropping `Whisper` (`whisper_free_state` then `whisper_free`) releases the model weights (`VM_ALLOCATE`: 598 MB to 208 KB on macOS Metal) and compute/KV Metal buffers (dirty `IOAccelerator (graphics)`: 85 MB to 1.3 MB), bringing an isolated daemon's Activity Monitor `phys_footprint` from 784 MB (681–690 MB on reload) back to 66–68 MB (19 MB before first load; ~613–718 MB / 90–92% returned across repeated cycles); the remaining ~47 MB above baseline is whisper.cpp's process-wide `ggml_metal_device` singleton (compiled Metal shader library and driver state, freed only at process exit, which also keeps reloads at ~175 ms instead of the cold 6 s build; only a separate engine process would return that ~47 MB).
Focusing any box with 🎤 sends `voice_model_warm` (`DeskComposer` `onFocus` -> `prewarmVoice`, sharing the one focus point with macOS live-speech prewarm), leaving every decision to the engine: it skips missing models (never triggering a download), unsupported processors and active sessions, coalesces repeated warm-ups (`warm_queued`), restarts the 45-minute idle clock when already loaded, and joins any load already running so a second load never starts. A press after entering a box therefore waits for no load; if focus remained inside the same box past 45 idle minutes, a press reloads in place (~176 ms on macOS Metal) while taking audio with no loss. A failed load notes `voice.model_load_failed` once and suppresses further warm-up retries while the model stays on disk until a press succeeds, so a broken backend or out-of-memory error does not retry a 574 MB load on every focus.
Because both `loader()` and `drop(model)` run outside `Mutex<Slot>` on the single engine thread, a session starting during load or unload queues immediately without blocking, takes its audio all the while with no sample lost, joins an in-flight load or waits for an in-flight unload before reloading (never holding two models at once), and cancels cleanly without reloading if dropped mid-unload.
Each phrase uses Whisper's full 30-second encoder window (`audio_ctx = 0`, `single_segment = true`, `no_timestamps = true`) because shortening `audio_ctx` caused large-v3-turbo to repeat final clauses on 4–15 s Korean phrases and degraded loanwords on the small test model; flash attention is turned on for macOS Metal only (CPU stays off where ggml's CPU f16 flash-attention kernel is slower than matrix multiply).
A session or warm-up that starts on an unloaded model reads `loading` while `loader()` runs (the first load in a daemon runs the SHA-256 read and on a Mac the Metal shader build, 5 to 13 seconds; reloads after an unload take ~0.2 s on Metal) and `ready` after, so a window that started a session says so rather than guess from the delay while taking audio all the while.
Audio lives only in memory: a phrase's samples are dropped once it is transcribed, and nothing of it is written to disk or to the log, which records only session ids, how a session ended, and timing numbers (`voice.model_loaded` `load_ms`, `voice.model_load_failed` `load_ms`, `voice.model_unloaded` `idle_ms`, `voice.phrase` `transcribe_ms` and `wait_ms`, and `voice.ended` `stop_ms`).
The engine waits for room when a connection has 32 results unsent, so a slow socket slows the engine rather than piling results up.

### Language

The `voice_start` wire accepts an optional `language` hint or `null` to detect language per phrase.
`vendor/whisper-rs-sys` patches `whisper_full_with_state` so language auto-detection applies `params.audio_ctx`, honors `params.abort_callback`, and reuses its encoder output (`kv_cross`) at `seek == 0` instead of running the 32-layer encoder a second time (`vendor/whisper-rs-sys/PATCHES.md`), cutting auto-detection overhead from a full second encoder pass to a single decoder step (~5–10 ms).
Because forcing the app's interface language onto speech spoken in another language silently mistranslates it (Korean speech with `language: "en"` turns into English), the window always sends `language: null` so the engine detects each phrase's language in place, keeping mixed Korean and English accurate on every interface language.

### The wire

The kinds, frames and reasons are in `contracts/hided-ws.schema.json` under `voice`, and `hided/src/voice/tests.rs` checks every frame the daemon sends against them.
Audio goes as binary frames framed like an attachment's (a 4-byte header length, the header JSON `{type: "voice_audio", session}`, then 16 kHz mono 16-bit little-endian samples), at most 64 KiB each.
Only a window of this machine sends the voice kinds (class `OwnWindow`).
A phone's sound comes in its own encrypted session's messages (`hided/src/mobile/dictation.rs`), over the same `Connection`, so a phone and a window share the machine's one session; a phone downloads no model.
The machine whose window has the microphone transcribes: a desktop showing another machine's view answers that view's voice frames on its own daemon (`remote_screen::join_view`) instead of passing them to the host, and a pane or bot on a connected device changes nothing, since the window's own daemon serves it.

## Consequences

Every build of `hided` compiles whisper.cpp, which adds cmake, a C++ compiler and libclang to what a build machine needs, and a few minutes to a clean build.
whisper.cpp runs in the daemon's process, so a fault inside it ends the daemon; a separate process for the engine would contain that at the cost of moving audio between processes, and is the step to take if it happens.
On Windows and Linux large-v3-turbo runs on the processor, so a phrase comes out later than on a Mac's GPU; a GPU there (CUDA or Vulkan) is a later change of the crate's features.
The real engine is read by `.github/workflows/voice-engine.yml`, which runs the ignored real-model test on Linux, Windows and macOS weekly, on demand and for a pull request that changes `hide-voice/` or `scripts/verify-cargo.sh`, outside `verify`, with the small model cached; the pull-request lanes run every other test with a stand-in engine.
A processor without AVX2 cannot dictate, which `docs/INSTALL.md`, What each system supports, says.
