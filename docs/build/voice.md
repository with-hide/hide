# The speech engine's native build

- Code: `hide-voice/Cargo.toml`, `hide-voice/build.rs`, `vendor/whisper-rs-sys/`, `scripts/verify-cargo.sh`, `.github/workflows/voice-engine.yml`
- Index: [BUILD.md](../BUILD.md)

## What a build machine needs for dictation

`hided` links `hide-voice`, which compiles whisper.cpp from the sources `whisper-rs-sys` carries, so every build of `hided` (a test build, a release, a device helper) needs three things beside the Rust toolchain:

| Need | Why | macOS | Windows | Linux |
| --- | --- | --- | --- | --- |
| CMake 3.14 or newer | builds whisper.cpp | `brew install cmake` | on GitHub's images; Visual Studio's own otherwise | `apt install cmake` |
| A C and C++ compiler | compiles it | Xcode's command line tools | MSVC (Visual Studio Build Tools) | `build-essential` |
| libclang | `bindgen` writes the Rust bindings from whisper.cpp's headers for the system being built | Xcode's, found by `xcode-select` | LLVM (`C:\Program Files\LLVM`, on GitHub's images) or `LIBCLANG_PATH` | `apt install libclang-dev` |

The `whisper-rs-sys` the workspace builds is the copy in `vendor/whisper-rs-sys`, with the GPU backends Hide does not build left out of its whisper.cpp and one change to its build script, which `PATCHES.md` there gives with the reason: a library search path only for a folder that holds a library, since cargo-nextest puts every such path on each test binary's `PATH` on Windows.
The bindings `whisper-rs-sys` ships for a build without libclang were written on Linux and name `int64_t` as a C `long`, which is 32 bits on Windows, so every build writes its own.
GitHub's macOS, Windows and Linux images carry all three; the Mac mini runner needs CMake from Homebrew on its `PATH`.

## A build any processor of its kind runs

whisper.cpp's build turns on every instruction the compiling processor has unless `GGML_NATIVE` is off, and a binary CI built that way would stop with an illegal instruction on an older processor.
`scripts/verify-cargo.sh`, which every build and check goes through, sets `GGML_NATIVE=OFF` over any value the caller carried, and `whisper-rs-sys` passes it to CMake.
It also names the x86-64 baseline in full, `GGML_SSE42`, `GGML_AVX`, `GGML_AVX2`, `GGML_BMI2`, `GGML_FMA` and `GGML_F16C` on (processors since about 2013): whisper.cpp's own defaults turn every one of them off when `SOURCE_DATE_EPOCH` is set or the build is a cross build, which would leave a much slower engine with no error. Other processors ignore them.
Nothing in CI or in packaging runs cargo past that script, which `scripts/tests/test_ci_verification_entrypoints.py` holds, as it holds that every mode of the script hands the baseline on. `hide-voice/build.rs` refuses a package's build (one that names its release in `HIDE_VERSION`) the settings did not reach, rather than ship a binary for one machine; a developer's own `cargo` run or an editor's builds for that machine and says so in a warning.
`hide_voice::cpu_supported` checks the same instructions at run time and refuses a processor without them ([0069](../adr/0069-dictation-on-this-machine.md#the-crate)); on Apple silicon and 64-bit Arm the baseline needs nothing beyond what every such processor has.
A debug build still compiles whisper.cpp with optimizations (`whisper-rs-sys` builds it `RelWithDebInfo`), so a test transcribes at nearly release speed.
On macOS the Metal backend's shaders are embedded in the binary (`GGML_METAL_EMBED_LIBRARY`), so nothing beside `hided` is shipped for it.
