#!/usr/bin/env python3
"""What Hide knows about one agent stays in its definition file
(`hide-agent-adapter/agents/*.toml`) and in that agent's own code
(docs/CODE_REVIEW.md, Every agent, system and host; docs/adr/0018-agent-definition-files.md).

Common code asks the agent's declaration (`AgentAdapter`, `Launch`,
`SessionFormat`) for a fact; it never asks which agent it has. This check
fails, naming file and line, when production Rust or TypeScript outside the
files named below

- spells an agent's name as a whole string: its id, an alias or a program of
  a definition file (`"codex"`, `"agy"`);
- Rust names one agent's variant of an enum, whole or as its first word
  (`AgentId::Codex`, `SessionFormat::Pi`, `LimitSource::CodexUsage`), takes the
  variants of an agent list in by a `use` that hides it (`use AgentId::*`), or
  declares a list of agents of its own (`enum Lane { Claude, Codex }`);
- TypeScript keys an object by an agent (`{ codex: … }`).

The names come from the definition files, so a new agent is covered with no
edit here. Comments and test code are not read (`scripts/rust_scan.py`), nor
is sample data. A file named after an agent is that agent's own and may name
it. Every other exception is listed with its reason, and one that matches
nothing any more fails too, so the lists hold only what is there.

Usage: scripts/check-agent-seam.py [root]   (root defaults to the checkout)
"""
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import rust_scan  # noqa: E402

# Files that hold several agents' facts or choose which agent's code runs, each
# with why. A file, never a folder: a new file that names an agent is a leak
# until it is named after the agent or listed here.
OWNERS = {
    # The declarations and what reads the definition files.
    "hide-agent-adapter/src/declarations.rs": "each agent's declaration, one row per agent",
    "hide-agent-adapter/src/definition/file.rs": "the names a definition file calls Hide's own code by",
    "hide-agent-adapter/src/journey.rs": "what the agent journey measured of one CLI",
    "hide-agent-adapter/src/lib.rs": "the lists of agents themselves",
    "hide-agent-adapter/src/usage.rs": "each agent's usage record and limits source",
    "hide-agent-adapter/src/web.rs": "what a kind of hook is called on a screen",
    # Hooks, plugins, folder trust and MCP files.
    "hide-agent-hooks/src/basic.rs": "Grok's and Cursor's hook events, read and answered",
    "hide-agent-hooks/src/bin/hide-agent-hooks.rs": "the hook program, which every agent's hook starts",
    "hide-agent-hooks/src/counters.rs": "how each hook tells a subagent's start and end",
    "hide-agent-hooks/src/diagnosis.rs": "why Claude Code's or Codex's hook does not run",
    "hide-agent-hooks/src/folder_trust.rs": "which writer records an agent's folder trust",
    "hide-agent-hooks/src/guardrails/payload.rs": "each hook's own shape of a tool call",
    "hide-agent-hooks/src/guidance.rs": "each agent's hook file: its events, its shape and its answer",
    "hide-agent-hooks/src/install.rs": "Claude Code's and Codex's hook entries",
    "hide-agent-hooks/src/mcp.rs": "Claude Code's second MCP file",
    "hide-agent-hooks/src/mcp/format.rs": "one converter per shape of MCP file",
    "hide-agent-hooks/src/mcp/paste.rs": "the `claude mcp add` and `codex mcp add` lines an operator pastes",
    "hide-agent-hooks/src/plugin.rs": "which script file an agent's extension is",
    "hide-agent-hooks/src/plugin/helper.rs": "which hook answer an agent's extension reads",
    "hide-agent-hooks/src/pre_tool.rs": "each hook's name for its shell tool",
    "hide-agent-hooks/src/runtime.rs": "Claude Code's and Codex's hook vocabulary",
    # Session readers.
    "hide-session/src/call_shell.rs": "the shell each agent's shell tool runs",
    "hide-session/src/catalog.rs": "how each agent lays its session files out in folders",
    "hide-session/src/conversation_cursor.rs": "which reader follows a session file",
    "hide-session/src/environment.rs": "Cursor's own variables",
    "hide-session/src/file_cache.rs": "the two agents whose file facts are kept between reads",
    "hide-session/src/label_owner.rs": "how each agent's file proves whose session it is",
    "hide-session/src/label_transcript.rs": "where each agent's records keep a title and a turn",
    "hide-session/src/lib.rs": "which reader finds and parses a session file",
    "hide-session/src/links.rs": "each agent's records of the calls a link is read from",
    "hide-session/src/native_file.rs": "how each agent names a session's folder and file",
    "hide-session/src/session_account.rs": "the agents that keep one account",
    "hide-session/src/session_activity.rs": "Cursor's session, which is a store and not a file",
    "hide-session/src/source/facts.rs": "where each agent's file says its session's identity",
    "hide-session/src/thread/mod.rs": "which converter draws a session",
    "hide-session/src/tools.rs": "each agent's records of a failed tool call",
    "hide-session/src/usage.rs": "which files of an agent hold its usage",
    "hide-session/src/usage/records.rs": "each agent's usage record",
    # Hide AI, Desk and the limits readers.
    "hide-ai/src/registry.rs": "each agent's Hide AI backend, one registration per agent",
    "hide-desk/src/adapter.rs": "each agent's ACP route and what its ACP server does its own way, one registration per agent",
    "hide-core/src/usage/limits/mod.rs": "which parser and folder a limits source reads with",
    "hide-host/src/usage.rs": "the readers of Claude Code's and Codex's limits, run on the node",
    # Drawings of two agents at work, one or two of them fixed by name.
    "web/src/MissionStartGuide.tsx": "how a mission is started from each of two agents, and a drawing of one",
    "web/src/components/first-run-ways.tsx": "the first run's drawing of two agents side by side",
    "web/src/components/kind-help-dialog.tsx": "the help's drawing of a mission's workers",
    # The install kit.
    "hide-kit/src/agent_kit.rs": "installs and removes each agent's hook, plugin, skill and trust",
    "hide-kit/src/agents.rs": "the kit's row of each agent: which hook piece and skill folder it installs",
    "hide-kit/src/device.rs": "installs Claude Code's and Codex's hooks on a device",
    "hide-kit/src/legacy.rs": "takes out the Claude Code and Codex hooks an older Hide wrote",
    "hide-kit/src/lib.rs": "Claude Code's and Codex's hooks, which are kit components of their own",
    "hide-kit/src/local.rs": "finds the Codex that writes its own hook trust",
    "hide-kit/src/retired_agents.rs": "what an older Hide installed for agents it no longer supports",
    "hide-kit/src/store/skill.rs": "the skill store's columns, one per skill folder",
    "hide-kit/src/targets.rs": "each account's hook piece, Claude Code's and Codex's being kit components",
}

# A variant that names one agent because the thing it names is that agent's
# alone, as a wire or a store carries it, with why. Any file may name these.
OWN_VARIANTS = {
    "Call::AntigravityFork": "agy's fork, which its node makes from agy's own index; a call of the node link",
    "Call::AntigravityForkMark": "agy's fork, which its node makes from agy's own index; a call of the node link",
    "Event::CodexDaemonDisable": "Codex's shared server, which no other agent has; the wire names it",
    "PaneConnectionReason::CodexSharedServer": "Codex's shared server, which no other agent has; the wire names it",
    "PaneReopenFailure::CodexUnread": "Codex's shared server, which no other agent has; the wire names it",
    "PartCause::CodexUntrusted": "Codex runs a hook only once the operator trusts it; the wire names it",
    "Self::AntigravityFork": "agy's fork, which its node makes from agy's own index; a call of the node link",
    "Self::AntigravityForkMark": "agy's fork, which its node makes from agy's own index; a call of the node link",
}

# Sample data: what a test, a demo, a practice world or a drawing shows.
SAMPLES = (
    "hide-core/src/schema/snapshot/written_parts/",
    "web/src/practice/",
    "web/src/docs/",
    "web/src/gallery/",
    "web/src/i18n/resources/practice/",
    "web/src/components/whats-new-scenes/",
    "web/src/mobile/demoData.ts",
)

# One line that names an agent in common code, with why it stays.
KNOWN_LINES = {
    "hide-core/src/environment.rs": {
        "self.codex_home = Some(AgentId::Codex.adapter().place_in(&home, AccountPath::State));":
            "the core's own registry of environment variables, CODEX_HOME one of them",
        "let codex = AgentId::Codex.adapter();":
            "the core's own registry of environment variables, CODEX_HOME one of them",
    },
    "hide-core/src/links/worker.rs": {
        'log_write(&code, "cursor");': "the reader's position in a file, not the agent Cursor",
    },
    "hide-core/src/runtime/memory_verify.rs": {
        "let (claude_code, codex_agent) = (AgentId::ClaudeCode.adapter(), AgentId::Codex.adapter());":
            "the two agents whose own instruction file Memory checks a card against",
    },
    "hide-node-link/src/sessions.rs": {
        '"claude",': "what a protocol 24 node read, a frozen contract",
        '"codex",': "what a protocol 24 node read, a frozen contract",
    },
    "hide-platform/src/programs.rs": {
        'home.join("AppData").join("Local").join("agy").join("bin"),':
            "a folder agy's Windows installer puts its program in",
    },
    "web/src/components/view-menu.tsx": {
        '<DropdownMenuShortcut className="flex items-center gap-xs"><AgentMark kind="claude" /><AgentMark kind="codex" /></DropdownMenuShortcut>':
            "two marks drawn beside a menu row as an example of agents",
    },
    "web/src/firstRun.ts": {
        'export const SUGGESTED_INSTALLS = ["claude-code", "codex"] as const;':
            "the two agents the first run suggests when none is installed, a product choice",
    },
    "web/src/usageHistory.ts": {
        'if (provider === "claude-code") return { account: "Claude Code" };':
            "a provider's id as another agent's records spell it",
    },
}

# `Cursor` that is no agent: a position in a buffer and a terminal's colour.
NOT_AGENTS = ("io", "DefaultColor")

# The lists of agents a `use` could take in whole.
LISTS = r"(?:AgentId|HookDialect|SessionFormat|Agent|AgentRuntime|GuidanceAgent)"

# At the checkout's root, the local-only harness namespace and vendored crates.
ROOT_SKIPPED = {"agents", "vendor", ".git"}
SKIPPED = {"target", "node_modules", "dist", "out", "examples", "vendor"}
WEB_ROOTS = ("web/src", "desktop/src")
WEB_TEST = re.compile(r"\.(?:test|spec)\.tsx?$|/e2e/|/generated/|/testing/")


def pascal(name: str) -> str:
    return "".join(part[:1].upper() + part[1:] for part in re.split(r"[-_.]", name))


def lists_of_agents(text: str, names: set):
    """Where `text`, with its literals and comments blanked, declares an enum
    that lists agents: one variant that is an agent's name, or two that start
    with different ones. `Cursor` alone is a word."""
    agents = {pascal(name) for name in names}
    for match in re.finditer(r"\benum\s+\w+[^{;]*\{", text):
        depth, position, body = 1, match.end(), []
        while position < len(text) and depth:
            char = text[position]
            depth += (char in "{([") - (char in "})]")
            if depth == 1 and char not in "})]":
                body.append(char)
            position += 1
        variants = re.findall(r"(?:^|,)\s*(?:#\s*)*(\w+)", "".join(body))
        starts = {agent for variant in variants for agent in agents
                  if re.fullmatch(rf"{agent}(?:[A-Z]\w*)?", variant)}
        if (starts.intersection(variants) - {"Cursor"}) or len(starts) > 1:
            yield match.start()


def rules(names: set) -> tuple:
    either = "|".join(sorted(map(re.escape, names), key=len, reverse=True))
    variant = "|".join(sorted({pascal(name) for name in names}, key=len, reverse=True))
    rust = (
        ("an agent's name", re.compile(rf'(?<![\w#])b?"(?:{either})"|\br#*"(?:{either})"#*')),
        ("one agent's variant", re.compile(
            rf"\b(?!(?:{'|'.join(NOT_AGENTS)})::)\w+::(?:{variant})\b")),
        ("a variant that starts with an agent's name", re.compile(
            rf"(?<![\w])(?:Self|[A-Z]\w*)::(?!Cursor)(?:{variant})[A-Z]\w*\b")),
        ("an agent list taken in whole", re.compile(
            rf"\b{LISTS}::(?:\*|\{{[^}}]*\b(?:{variant})\b)")),
    )
    web = (
        ("an agent's name", re.compile(rf"""(["'])(?:{either})\1""")),
        # `cursor`, `pi` and the like are words of CSS and mathematics too.
        ("an object keyed by an agent", re.compile(
            r"[{,]\s*(?:claude|codex|grok|omp|agy|antigravity)\s*:")),
    )
    return rust, web


def rust_files(root: pathlib.Path):
    for path in sorted(root.rglob("*.rs")):
        relative = path.relative_to(root)
        if relative.parts[0] not in ROOT_SKIPPED and not SKIPPED.intersection(relative.parts[:-1]):
            yield relative.as_posix(), path


def rust_text(source: str) -> str:
    """The file with its comments and test items blanked."""
    return rust_scan.strip_test_items(rust_scan.strip(source), rust_scan.strip(source, keep_literals=True))


def web_text(source: str) -> str:
    """The file with its comments blanked and its line numbers kept."""
    comment = re.compile(r"""("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')|/\*.*?\*/|(?<![:\w])//[^\n]*""", re.S)
    return comment.sub(lambda match: match.group(1) or re.sub(r"[^\n]", " ", match.group(0)), source)


def sources(root: pathlib.Path, names: set):
    """Every production file: its path, its language and where it is."""
    tested = rust_scan.test_modules(root, [root / name for name in sorted({
        relative.split("/")[0] for relative, _ in rust_files(root)})])
    for relative, path in rust_files(root):
        if not (rust_scan.test_file(relative) or relative in tested or rust_scan.agent_module(relative, names)):
            yield relative, "rust", path
    for folder in WEB_ROOTS:
        for path in sorted((root / folder).rglob("*.ts*")):
            relative = path.relative_to(root).as_posix()
            if path.suffix in (".ts", ".tsx") and not WEB_TEST.search(relative):
                yield relative, "web", path


def scan(root: pathlib.Path) -> tuple:
    """The leaks, and the exceptions that matched a line."""
    names = rust_scan.agent_names(root)
    if not names:
        raise SystemExit("no agent definition files under hide-agent-adapter/agents")
    by_kind = dict(zip(("rust", "web"), rules(names)))
    leaks, used = [], set()
    for relative, kind, path in sources(root, names):
        if relative.startswith(SAMPLES):
            continue
        # Most files name no agent even in a comment, so only the rest are
        # read for what is code.
        raw = path.read_text(encoding="utf-8", errors="replace")
        if not any(pattern.search(raw) for _, pattern in by_kind[kind]) and not (
                kind == "rust" and re.search(r"\benum\b", raw)):
            continue
        text = rust_text(raw) if kind == "rust" else web_text(raw)
        lines = text.split("\n")
        found = [(what, match.start(), match.group(0)) for what, pattern in by_kind[kind]
                 for match in pattern.finditer(text)]
        if kind == "rust":
            found += [("a list of agents declared", start, "")
                      for start in lists_of_agents(rust_scan.strip(text), names)]
        for what, start, word in found:
            number = text.count("\n", 0, start) + 1
            line = lines[number - 1].strip()
            if word in OWN_VARIANTS:
                used.add(word)
            elif relative in OWNERS:
                used.add(relative)
            elif line in KNOWN_LINES.get(relative, ()):
                used.add((relative, line))
            else:
                leaks.append(f"{relative}:{number}: {what}: {line}")
    return sorted(set(leaks), key=lambda leak: (leak.split(":")[0], int(leak.split(":")[1]))), used


def main() -> int:
    root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else pathlib.Path(__file__).parent.parent).resolve()
    leaks, used = scan(root)
    declared = set(OWNERS) | set(OWN_VARIANTS) | {(file, line) for file, known in KNOWN_LINES.items() for line in known}
    stale = [] if len(sys.argv) > 1 else sorted(map(str, declared - used))
    if leaks:
        print("An agent named outside its definition file and its own code:", file=sys.stderr)
        for leak in leaks:
            print(f"  {leak}", file=sys.stderr)
        print(
            "Ask the agent's declaration for the fact (AgentAdapter, Launch, SessionFormat, or"
            " contracts/agent-adapters.json on the web); a fact it lacks goes into"
            " hide-agent-adapter/agents/*.toml, and code only one agent needs into a file named"
            " after that agent.",
            file=sys.stderr,
        )
    if stale:
        print("Exceptions of scripts/check-agent-seam.py that match nothing any more:", file=sys.stderr)
        for exception in stale:
            print(f"  {exception}", file=sys.stderr)
    if leaks or stale:
        return 1
    print("agent seam: no agent named outside its definition file and its own code")
    return 0


if __name__ == "__main__":
    sys.exit(main())
