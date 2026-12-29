"""`scripts/build-relay-wasm.sh` builds once for the same sources.

Every web test, typecheck and dev server runs it first, so a run with nothing
to build starts no Cargo. The real script runs here against stand-ins for the
tools it calls.
"""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BUILD = '''#!/usr/bin/env bash
echo build >> calls
[[ ! -e fail ]] || exit 1
mkdir -p target/wasm32-unknown-unknown/release && : > target/wasm32-unknown-unknown/release/hide_relay_protocol.wasm
'''
BINDGEN = '''#!/usr/bin/env bash
if [[ "$1" == --version ]]; then echo "wasm-bindgen 1.2.3"; exit 0; fi
mkdir -p hide-relay-protocol/pkg && echo js > hide-relay-protocol/pkg/relay.js && echo wasm > hide-relay-protocol/pkg/relay_bg.wasm
'''


class BuildRelayWasm(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.write('Cargo.lock', '[[package]]\nname = "wasm-bindgen"\nversion = "1.2.3"\n')
        self.write('Cargo.toml', '[workspace]\n')
        self.write('rust-toolchain.toml', '[toolchain]\n')
        self.write('hide-relay-protocol/Cargo.toml', '[package]\n')
        self.write('hide-relay-protocol/src/lib.rs', '// one\n')
        self.write('scripts/toolchain-env.sh', '')
        self.write('scripts/verify-cargo.sh', BUILD)
        for tool in ('wasm-bindgen', 'wasm-bindgen.exe'):
            self.write(f'target/relay-tools/bin/{tool}', BINDGEN, executable=True)
        self.write('bin/rustup', '#!/usr/bin/env bash\n', executable=True)
        shutil.copy(ROOT / 'scripts/build-relay-wasm.sh', self.root / 'scripts/build-relay-wasm.sh')

    def write(self, name, text, executable=False):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8', newline='\n')
        if executable:
            path.chmod(0o755)

    def run_script(self):
        env = {**os.environ, 'PATH': f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}"}
        return subprocess.run(['bash', 'scripts/build-relay-wasm.sh'], cwd=self.root, env=env,
                              capture_output=True, text=True, stdin=subprocess.DEVNULL)

    def builds(self):
        calls = self.root / 'calls'
        return len(calls.read_text().splitlines()) if calls.exists() else 0

    def built(self):
        done = self.run_script()
        self.assertEqual(done.returncode, 0, done.stderr)
        return self.builds()

    def test_the_same_sources_are_built_once(self):
        self.assertEqual(self.built(), 1)
        self.assertEqual(self.built(), 1)

    def test_a_changed_source_manifest_or_lockfile_is_built_again(self):
        self.built()
        for count, (name, text) in enumerate((
            ('hide-relay-protocol/src/lib.rs', '// two\n'),
            ('hide-relay-protocol/src/added.rs', ''),
            ('hide-relay-protocol/Cargo.toml', '[package]\nname = "x"\n'),
            ('rust-toolchain.toml', '[toolchain]\nchannel = "1"\n'),
            ('Cargo.lock', '[[package]]\nname = "wasm-bindgen"\nversion = "1.2.3"\n# moved\n'),
        ), start=2):
            self.write(name, text)
            self.assertEqual(self.built(), count, name)

    def test_a_package_that_lost_a_file_is_built_again(self):
        self.built()
        (self.root / 'hide-relay-protocol/pkg/relay_bg.wasm').unlink()
        self.assertEqual(self.built(), 2)

    def test_a_failed_build_stops_the_caller_and_does_not_count_as_built(self):
        self.built()
        self.write('hide-relay-protocol/src/lib.rs', '// two\n')
        self.write('fail', '')
        self.assertNotEqual(self.run_script().returncode, 0)
        # Back to what the package was once built from: it may be half replaced.
        self.write('hide-relay-protocol/src/lib.rs', '// one\n')
        (self.root / 'fail').unlink()
        self.assertEqual(self.built(), 3)


if __name__ == '__main__':
    unittest.main()
