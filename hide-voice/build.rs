//! Checks that whisper.cpp is built for the processors Hide supports
//! (docs/build/voice.md): whisper-rs-sys passes every `GGML_*` variable to
//! CMake, and `scripts/verify-cargo.sh`, which every build of a package and
//! every CI lane goes through, sets them
//! (`scripts/tests/test_ci_verification_entrypoints.py` holds that). A
//! package's build without them would ship a daemon for the compiling
//! processor alone, which stops with an illegal instruction elsewhere, so it
//! is refused; any other build, a developer's own `cargo` run or an editor's,
//! runs only on the machine that built it, so it is built for that machine
//! and says so.

fn main() {
    let mut wanted = vec![("GGML_NATIVE", "OFF")];
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        wanted.extend(
            [
                "GGML_SSE42",
                "GGML_AVX",
                "GGML_AVX2",
                "GGML_BMI2",
                "GGML_FMA",
                "GGML_F16C",
            ]
            .map(|name| (name, "ON")),
        );
    }
    // A package's build names the release it makes (`desktop/scripts`).
    println!("cargo:rerun-if-env-changed=HIDE_VERSION");
    let packaged = std::env::var_os("HIDE_VERSION").is_some();
    for (name, value) in wanted {
        println!("cargo:rerun-if-env-changed={name}");
        let set = std::env::var(name).unwrap_or_default();
        if set == value {
            continue;
        }
        assert!(
            !packaged,
            "{name} must be {value} for whisper.cpp in a package (found {set:?}); build through scripts/verify-cargo.sh, which sets it"
        );
        println!(
            "cargo:warning=whisper.cpp is built for this processor alone ({name} is {set:?}, not {value}); build through scripts/verify-cargo.sh for a binary other machines run"
        );
        return;
    }
}
