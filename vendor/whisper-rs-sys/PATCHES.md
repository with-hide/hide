# whisper-rs-sys: where it comes from and what changed

This is `whisper-rs-sys` 0.15.0 from crates.io (Unlicense; https://codeberg.org/tazz4843/whisper-rs), which builds whisper.cpp 1.8.3 (MIT, `whisper.cpp/LICENSE`) with CMake and writes its Rust bindings with bindgen.
`hide-voice` reaches it through `whisper-rs` 0.16.0; the root manifest's `[patch.crates-io]` puts this copy in place of the published crate, so it is not a workspace member and keeps its upstream edition.

## Hide's changes

| File | Change |
| --- | --- |
| `build.rs` | `add_link_search_path` prints a library search path only for a folder of the CMake build tree that holds a library (`.a` or `.lib`), where upstream printed one for every folder of the tree. cargo-nextest puts each such path on the library path of every test binary of a run (`rust-build-meta.linked-paths`), which is `PATH` on Windows: the dozens of build folders made `PATH` longer than `cmd.exe` searches, and every test that starts `powershell.exe` or another program by name failed with "is not recognized as an internal or external command" (pull request #4141's first two Windows runs). |
| `build.rs` (2) | It reruns when one of the `GGML_*` variables `scripts/verify-cargo.sh` sets changes (`rerun-if-env-changed`), so a build made with another processor baseline is never reused; upstream hands every `GGML_*` variable to CMake but tells cargo of none. |
| `whisper.cpp/ggml/src/` | The backends Hide does not build are left out: `ggml-cann`, `ggml-cuda`, `ggml-hexagon`, `ggml-hip`, `ggml-musa`, `ggml-opencl`, `ggml-rpc`, `ggml-sycl`, `ggml-vulkan`, `ggml-webgpu`, `ggml-zdnn` and `ggml-zendnn`. ggml's CMake adds a backend's folder only when its option is on (`ggml_add_backend`), and none is: the CPU backend, Metal and BLAS (Apple's Accelerate) are what `hide-voice` builds. A GPU backend for Windows or Linux brings its folder back from the same release. |
| `whisper.cpp/ggml/src/ggml-cpu/kleidiai/`, `whisper.cpp/cmake/FindFFmpeg.cmake` | Left out: KleidiAI kernels (`GGML_CPU_KLEIDIAI`) and FFmpeg input (`WHISPER_FFMPEG`) are off, and CMake reads neither then. Their headers named their authors' email addresses, which `scripts/check-no-workstation-identity.sh` refuses in a tracked file. |
| `whisper.cpp/ggml/include/ggml-opt.h`, `whisper.cpp/ggml/include/gguf.h` | The "Module maintainer" comment keeps its author's name and handle and leaves out the email address, for the same check; no code changed. |
| `build.rs` (3) | Walks `whisper.cpp/` to emit `rerun-if-changed` for every file and directory and syncs changed files into `OUT_DIR/whisper.cpp` on incremental/cached builds (rewriting only files whose bytes differ), so edits to `whisper.cpp`, `ggml`, or headers recompile instead of reusing a stale copy. |
| `whisper.cpp/src/whisper.cpp` | `whisper_full_with_state` sets `state->exp_n_audio_ctx = params.audio_ctx` before language auto-detection, threads `params.abort_callback` into auto-detection, and reuses auto-detection's encoder output (`kv_cross`) at `seek == 0` when no `encoder_begin_callback` is set. Upstream set `audio_ctx` only after auto-detection and ran the full 32-layer encoder a second time on identical audio, roughly doubling transcription time whenever language was `"auto"`. |
| `Cargo.toml` | A header saying so; otherwise as published. |
| `LICENSE` | Added: the Unlicense text of the whisper-rs project, which the published crate names in its manifest but does not carry. whisper.cpp's MIT license stays in `whisper.cpp/LICENSE`. |
| every other file | As published. |

## Moving to a newer release

Unpack the new `whisper-rs-sys` crate over this folder, leave the unused backends above out again, and re-apply both:
1. the `build.rs` changes (library-only search paths, `GGML_*` `rerun-if-env-changed`, and `whisper.cpp/` tree watch/sync), and
2. the `whisper.cpp/src/whisper.cpp` `whisper_full_with_state` patch (unless upstream whisper.cpp already applies `params.audio_ctx` and `params.abort_callback` in language auto-detection and reuses `kv_cross` at `seek == 0`; dropping it silently doubles per-phrase auto-detect latency without failing unit tests).

Drop this vendored copy and the `[patch.crates-io]` entry only once upstream `whisper-rs-sys` prints search paths solely for folders holding a library, passes `rerun-if-env-changed` for `GGML_*`, and ships a `whisper.cpp` that does not encode twice on `"auto"` language detection.
