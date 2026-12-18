# The speech engine's native build

- Code: `hide-voice/Cargo.toml`, `.cargo/config.toml`
- Index: [BUILD.md](../BUILD.md)

## What a build machine needs for dictation

`hided` links `hide-voice`, which compiles whisper.cpp from the sources `whisper-rs-sys` carries, so every build of `hided` (a test build, a release, a device helper) needs three things beside the Rust toolchain:

| Need | Why | macOS | Windows | Linux |
| --- | --- | --- | --- | --- |
| CMake 3.14 or newer | builds whisper.cpp | `brew install cmake` | on GitHub's images; Visual Studio's own otherwise | `apt install cmake` |
| A C and C++ compiler | compiles it | Xcode's command line tools | MSVC (Visual Studio Build Tools) | `build-essential` |
| libclang | `bindgen` writes the Rust bindings from whisper.cpp's headers for the system being built | Xcode's, found by `xcode-select` | LLVM (`C:\Program Files\LLVM`, on GitHub's images) or `LIBCLANG_PATH` | `apt install libclang-dev` |

The bindings `whisper-rs-sys` ships for a build without libclang were written on Linux and name `int64_t` as a C `long`, which is 32 bits on Windows, so every build writes its own.
GitHub's macOS, Windows and Linux images carry all three; the Mac mini runner needs CMake from Homebrew on its `PATH`.

## A build any processor of its kind runs

whisper.cpp's build turns on every instruction the compiling processor has unless `GGML_NATIVE` is off, and a binary CI built that way would stop with an illegal instruction on an older processor.
`.cargo/config.toml` sets `GGML_NATIVE=OFF` for every cargo command in the workspace, which `whisper-rs-sys` passes to CMake.
On x86-64 the code then needs AVX2, FMA and F16C (processors since about 2013), and `hide_voice::cpu_supported` refuses a session on one without them instead of letting it crash ([0069](../adr/0069-dictation-on-this-machine.md#the-crate)); on Apple silicon and 64-bit Arm the baseline needs nothing beyond what every such processor has.
A debug build still compiles whisper.cpp with optimizations (`whisper-rs-sys` builds it `RelWithDebInfo`), so a test transcribes at nearly release speed.
On macOS the Metal backend's shaders are embedded in the binary (`GGML_METAL_EMBED_LIBRARY`), so nothing beside `hided` is shipped for it.
