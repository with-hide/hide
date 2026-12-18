//! Refuses a build whose whisper.cpp would not run on the processors Hide
//! supports (docs/build/voice.md): whisper-rs-sys passes every `GGML_*`
//! variable to CMake, and `scripts/verify-cargo.sh` sets them, but a cargo
//! run past that script would build for the compiling machine alone, and the
//! binary would stop with an illegal instruction elsewhere.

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
    for (name, value) in wanted {
        println!("cargo:rerun-if-env-changed={name}");
        let set = std::env::var(name).unwrap_or_default();
        assert!(
            set == value,
            "{name} must be {value} for whisper.cpp (found {set:?}); build through scripts/verify-cargo.sh, which sets it"
        );
    }
}
