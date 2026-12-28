"""How the repository's source checks read Rust: comments and literals
blanked with line numbers kept, what only a test build compiles told apart,
and the module each file of a crate's targets belongs to, for
`check-core-touches-no-machine.py`, `check-agent-folders.sh`,
`check-agent-seam.py` and `scripts/ci-repeat.py`; and which files are one
agent's own, for the two checks that let such a file name its agent.
"""
import json
import pathlib
import re
import tomllib

_LITERALS = (
    r"b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\}|.)|[^'\\\n])'"
    r"|(?<![A-Za-z0-9_])b?r(#*)\".*?\"\1"
    r"|b?\"(?:\\.|[^\"\\])*\""
)
_COMMENTS_AND_LITERALS = re.compile(r"/\*.*?\*/|//[^\n]*|" + _LITERALS, re.S)
_TEST_MODULE = re.compile(
    r"#\[cfg\((?:all\()?test\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"
)
# The same declaration before its comments are blanked: only a file that
# matches this can match the one above, and few do.
_MAYBE_TEST_MODULE = re.compile(
    r"#\[cfg\((?:all\()?test\b[^\]]*\](?:\s|#\[[^\]]*\]|//[^\n]*|/\*.*?\*/)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;",
    re.S,
)
# What a module declaration looks like once comments and literals are blanked:
# the attributes written above it, the `mod name` and how it ends. A brace is
# its own token, so `mod x { ... }` can be told apart from `mod x;` and the
# enclosing items can be followed. The attributes are read with the
# declaration, because one written above it is the declaration's: a
# `#[cfg(test)]` there means only a test build compiles the module, and a
# `#[path]` there names its file.
_MODULE_TOKEN = re.compile(
    r"(?P<attrs>(?:#\[[^\]]*\]\s*)*)(?:\bpub(?:\([^)]*\))?\s+)?\bmod\s+(?P<name>[A-Za-z_]\w*)\s*(?P<end>[;{])"
    r"|(?P<brace>[{}])"
)
_PATH_ATTRIBUTE = re.compile(r'#\[path\s*=\s*"([^"]+)"\s*\]')
# A gate that turns a module on for a test build: `test`, `all(test, unix)`,
# `any(windows, test)`. `not(test)` is the one that turns it on elsewhere.
_TEST_GATE = re.compile(r"#\[cfg\((?!not\()(?P<body>[^]]*)\)\]")


def _blank(text: str) -> str:
    return re.sub(r"[^\n]", " ", text)


def strip(text: str, keep_literals: bool = False) -> str:
    """Blanks comments and, unless `keep_literals`, string and character
    literals, keeping line numbers: a brace in a string cannot end an item
    early and a path in a message is not code. A kept literal still hides
    the comment markers inside it."""

    def replace(match: re.Match) -> str:
        token = match.group(0)
        if keep_literals and not token.startswith(("//", "/*")):
            return token
        return _blank(token)

    return _COMMENTS_AND_LITERALS.sub(replace, text)


def agent_names(root: pathlib.Path) -> set:
    """Every name an agent goes by in code: the id, aliases and programs of
    each definition file, so an agent added there is known with no edit here."""
    names = set()
    for path in sorted((root / "hide-agent-adapter/agents").glob("*.toml")):
        definition = tomllib.loads(path.read_text(encoding="utf-8"))
        names.update([definition["id"], *definition.get("aliases", []), *definition.get("executables", [])])
    return names


# Folders below a home that programs share, where an agent's own is the one
# below: the systems' own places for settings and data, and `.gemini`, which
# Antigravity's two folders share with the retired Gemini CLI's settings.
SHARED_FOLDERS = (
    ".config", ".local/share", ".local/state", ".cache", "AppData/Local", "AppData/Roaming",
    "Library/Application Support", ".gemini",
)


def agent_folders(root: pathlib.Path) -> dict:
    """Each folder below a home that an agent Hide supports
    (`contracts/agent-adapters.json`) keeps an account in, on every system,
    with the agent's id, as its definition file says (`[account.paths]` with
    the defaults of `[account.vars]`), so an agent added there is known with no
    edit here. `hide_agent_adapter::resolve` is the reader the product asks;
    `test_check_agent_folders.py` holds this one to what it answers."""
    listed = {row["id"] for row in json.loads((root / "contracts/agent-adapters.json").read_text(encoding="utf-8"))}
    folders, read = {}, set()
    for path in sorted((root / "hide-agent-adapter/agents").glob("*.toml")):
        definition = tomllib.loads(path.read_text(encoding="utf-8"))
        if definition["id"] not in listed:
            continue
        read.add(definition["id"])
        account = definition.get("account", {})
        places = [place for value in account.get("paths", {}).values()
                  for place in (value.values() if isinstance(value, dict) else [value])
                  if isinstance(place, str)]
        for system in ("default", "windows_default"):
            for place in places:
                for name, variable in account.get("vars", {}).items():
                    folder = variable.get(system) or variable.get("default")
                    if folder:
                        place = place.replace(f"{{{name}}}", folder)
                if place.startswith("~/"):
                    folders[_own_folder(place[2:])] = definition["id"]
    if read != listed:
        raise SystemExit(f"no definition file in hide-agent-adapter/agents for {sorted(listed - read)}")
    if nowhere := sorted(listed - set(folders.values())):
        raise SystemExit(f"[account.paths] names no place below the home for {nowhere} "
                         "(hide-agent-adapter/agents/<id>.toml)")
    return folders


def _own_folder(place: str) -> str:
    """The folder at the top of a place below a home, or the one below a
    folder that programs share."""
    for shared in SHARED_FOLDERS:
        if place.startswith(shared + "/"):
            return f"{shared}/{place[len(shared) + 1:].split('/')[0]}"
    return place.split("/")[0]


def agent_module(relative: str, names: set) -> bool:
    """Whether a file is one agent's own: its name, or a folder it sits in, is
    the agent's or starts with it (`codex_launch.rs`, `login/claude.rs`)."""
    parts = relative.split("/")
    parts[-1] = pathlib.PurePosixPath(parts[-1]).stem
    owned = {name.replace("-", "_") for name in names}
    return any(
        part == name or part.startswith((f"{name}_", f"{name}-", f"{name}."))
        for part in parts for name in owned
    )


def strip_test_items(text: str, kept: str | None = None) -> str:
    """Blanks every item behind `#[cfg(test)]`, keeping line numbers. The items
    are found in `text`; with `kept`, the same text with its literals, they are
    blanked there, so a brace in a string cannot end one early."""
    out = list(kept if kept is not None else text)
    for match in re.finditer(r"#\[cfg\((all\()?test\b[^\]]*\]", text):
        start, position, depth, end = match.start(), match.end(), 0, None
        while position < len(text):
            char = text[position]
            if char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
                if depth == 0:
                    end = position + 1
                    break
            elif char == ";" and depth == 0:
                end = position + 1
                break
            position += 1
        if end is None:
            continue
        for index in range(start, end):
            if out[index] != "\n":
                out[index] = " "
    return "".join(out)


def test_file(relative: str) -> bool:
    """A Rust file only tests use, by its name or a `tests` folder."""
    name = relative.rsplit("/", 1)[-1]
    return name == "tests.rs" or name.endswith("_tests.rs") or "/tests/" in f"/{relative}"


def test_modules(root: pathlib.Path, trees: list) -> set:
    """Module files (relative to `root`) a parent declares behind
    `#[cfg(test)]` (or a cfg that requires test), which only a test build
    compiles."""
    found = set()
    for parent in (path for tree in trees for path in tree.rglob("*.rs")):
        raw = parent.read_text()
        if not _MAYBE_TEST_MODULE.search(raw):
            continue
        text = strip(raw)
        directory = parent.parent if parent.name in ("lib.rs", "mod.rs", "main.rs") else parent.with_suffix("")
        for match in _TEST_MODULE.finditer(text):
            name = match.group(1)
            for candidate in (directory / f"{name}.rs", directory / name / "mod.rs"):
                if candidate.exists():
                    found.add(candidate.relative_to(root).as_posix())
    return found


def _children_directory(file: pathlib.Path) -> pathlib.Path:
    """Where a module file's own children sit: beside `lib.rs`, `main.rs` and
    `mod.rs`, and below a file named after its module (`runtime.rs` keeps
    `runtime/`)."""
    return file.parent if file.name in ("lib.rs", "main.rs", "mod.rs") else file.with_suffix("")


def _declared_file(file: pathlib.Path, directory: pathlib.Path, name: str, path_attribute: str | None) -> pathlib.Path | None:
    """The file a module declaration reads.

    A `#[path]` is relative to the folder the declaring file sits in, so
    `#[path = "bootstrap.rs"]` in `ssh/host.rs` names `ssh/bootstrap.rs`.
    Without one, the name's own file and its `mod.rs` are tried in the folder
    the declaring module's children live in.
    """
    if path_attribute is not None:
        target = (file.parent / path_attribute)
        return target.resolve() if target.is_file() else None
    for candidate in (directory / f"{name}.rs", directory / name / "mod.rs"):
        if candidate.is_file():
            return candidate.resolve()
    return None


def module_tree(root: pathlib.Path, targets: list) -> dict:
    """Each source file's module path and what only a test build compiles in it.

    `targets` are a crate's build targets as `(name, path)` pairs
    (`("lib", src/lib.rs)`, `("bin", src/main.rs)`), whose modules are read the
    way rustc reads them: a declaration in one file reaches the file its name
    or `#[path]` names, and a `mod name { ... }` block holds what it declares.
    The answer, keyed by the resolved path, is `{"target": "lib", "module":
    "runtime::tests", "test_only": True, "inline_tests": ["clear_tests"]}`: the
    target the file is built into, the module every test name of that file
    begins with, whether only a test build compiles the file, and the
    test-gated module blocks it declares.

    `scripts/ci-repeat.py` selects a changed test by these names, so a file
    no target declares reaches neither key and the caller falls back to the
    file's own path.
    """
    found = {}
    for name, target in targets:
        _read_modules(pathlib.Path(target).resolve(), name, "", False, found, set())
    return found


def _read_modules(file: pathlib.Path, target: str, module: str, test_only: bool, found: dict, seen: set) -> None:
    if file in seen:
        return
    seen.add(file)
    entry = found.setdefault(file, {"target": target, "module": module, "test_only": test_only, "inline_tests": []})
    raw = file.read_text(encoding="utf-8", errors="replace")
    # `strip` keeps every offset, so a span found in the stripped text reads
    # the same span of the raw text: the attributes are read there, because a
    # `#[path = "x.rs"]` value is a string literal `strip` blanks.
    text = strip(raw)
    # Each frame is one open item: the module it declares and the folder its
    # children read from. The file's own frame is the first.
    frames = [{"module": module, "directory": _children_directory(file), "test": test_only}]
    for match in _MODULE_TOKEN.finditer(text):
        if match.group("brace") == "{":
            frames.append(dict(frames[-1]))
            continue
        if match.group("brace") == "}":
            if len(frames) > 1:
                frames.pop()
            continue
        attributes = raw[match.start("attrs"):match.end("attrs")]
        name = match.group("name")
        enclosing = frames[-1]
        child = f"{enclosing['module']}::{name}" if enclosing["module"] else name
        gated = enclosing["test"] or _test_gate(attributes)
        path_attribute = _PATH_ATTRIBUTE.search(attributes)
        path_attribute = path_attribute.group(1) if path_attribute else None
        if match.group("end") == "{":
            frames.append({"module": child, "directory": enclosing["directory"] / name, "test": gated})
            if gated:
                entry["inline_tests"].append(child)
        else:
            declared = _declared_file(file, enclosing["directory"], name, path_attribute)
            if declared is not None:
                _read_modules(declared, target, child, gated, found, seen)


def _test_gate(attributes: str) -> bool:
    """True when a `#[cfg]` among a declaration's attributes turns it on only
    for a test build: `test`, `all(test, unix)` or `any(windows, test)`."""
    return any(re.search(r"(?<![A-Za-z_])test(?![A-Za-z_])", match.group("body"))
               for match in _TEST_GATE.finditer(attributes))
