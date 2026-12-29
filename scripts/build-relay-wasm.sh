#!/usr/bin/env bash
# Build the browser ABI from the same locked Rust source as hided.
set -euo pipefail
cd "$(dirname "$0")/.."
package=hide-relay-protocol/pkg
# What the package is made of. One already built from the same is kept, so a
# web test, typecheck or dev server starts no Cargo at all (docs/BUILD.md,
# "Mobile relay WebAssembly").
built_from=$(python3 - <<'PY'
import hashlib
from pathlib import Path

sources = [Path(name) for name in (
    "Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml",
    "scripts/build-relay-wasm.sh", "hide-relay-protocol/Cargo.toml",
)]
sources += Path("hide-relay-protocol/src").rglob("*")
digest = hashlib.sha256()
for path in sorted(path for path in sources if path.is_file()):
    content = hashlib.sha256(path.read_bytes()).hexdigest()
    digest.update(f"{path.as_posix()} {content}\n".encode())
print(digest.hexdigest())
PY
)
if [[ -f "$package/relay.js" && -f "$package/relay_bg.wasm" && "$(cat "$package/built-from" 2>/dev/null)" == "$built_from" ]]; then
    exit 0
fi
# A build that stops half way must not pass for this one or the one before.
rm -f "$package/built-from"
. scripts/toolchain-env.sh
rustup target add wasm32-unknown-unknown
# The binding generator must exactly match the library's Cargo.lock version.
binding_version=$(python3 -c 'import tomllib; print(next(p["version"] for p in tomllib.load(open("Cargo.lock", "rb"))["package"] if p["name"] == "wasm-bindgen"))')
tool_root="$PWD/target/relay-tools"
exe_suffix=""
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) exe_suffix=".exe" ;; esac
if [[ ! -x "$tool_root/bin/wasm-bindgen$exe_suffix" ]] || [[ "$("$tool_root/bin/wasm-bindgen$exe_suffix" --version)" != "wasm-bindgen $binding_version" ]]; then
    cargo install wasm-bindgen-cli --version "=$binding_version" --locked --root "$tool_root" --target-dir "$PWD/target/relay-tools-build"
fi
bash scripts/verify-cargo.sh build -p hide-relay-protocol --lib --release --target wasm32-unknown-unknown
"$tool_root/bin/wasm-bindgen$exe_suffix" target/wasm32-unknown-unknown/release/hide_relay_protocol.wasm \
    --target web --out-dir "$package" --out-name relay
printf '{"type":"module","private":true}\n' > "$package/package.json"
printf '%s\n' "$built_from" > "$package/built-from"
