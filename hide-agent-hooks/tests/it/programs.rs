//! The helper as a test runs it against the hook's budget (`stand_ins`).

use std::path::{Path, PathBuf};

use hide_platform::programs::Program;

use crate::stand_ins;

/// The helper cargo built. A fixture places it with `stand_ins::place`
/// before starting its deadline; macOS admits that private signed copy,
/// rather than starting the linker-signed build output first.
pub fn hook() -> &'static Path {
    let hook = Path::new(env!("CARGO_BIN_EXE_hide-agent-hooks"));
    #[cfg(not(target_os = "macos"))]
    stand_ins::ready(hook);
    hook
}

/// The helper in `folder`, as the install kit lays it out: with a `hide`
/// beside it, which a refusal names for the agent to run. The hook asks the
/// daemon itself and starts no `hide`, so the file is empty: a hook that
/// started it would fail the test.
pub fn kit(folder: &Path) -> PathBuf {
    let helper = folder.join(hide_agent_hooks::HELPER_BINARY_NAME);
    stand_ins::place(hook(), &helper);
    std::fs::write(hide_beside(&helper), "").unwrap();
    helper
}

/// The `hide` a refusal of `helper` names.
pub fn hide_beside(helper: &Path) -> PathBuf {
    helper.with_file_name(format!("hide{}", std::env::consts::EXE_SUFFIX))
}

/// The stand-in `codex` (`fixtures/fake-codex.py`) for the account at `home`:
/// Windows starts Python through the launcher beside it, and Unix by the
/// script's first line. Its first start in a checkout would wait inside
/// `initialize`'s deadline (issue 824), so it is paid here.
pub fn fake_codex(home: &Path) -> Program {
    let name = if cfg!(windows) {
        "fake-codex.cmd"
    } else {
        "fake-codex.py"
    };
    let codex = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    stand_ins::ready(&codex);
    Program::named(
        codex,
        hide_platform::programs::cli_path_with(home, None).unwrap(),
    )
}
