"""Admission and operator watch for a local keyless journey, never a login run."""

import os
from pathlib import Path
import stat

from agent_live_check.protection import MAX_CONFIG_FILES, ProtectionError, shared_configuration_bytes
from . import claude_watch, database_watch
from .contract import load_contract
from .watch_markers import MAX_SCAN_BYTES, Markers


def on_windows_too(names, rows):
    """`names`, folders and files of the agents below a HOME, and each one of an
    agent that keeps its folder elsewhere on Windows at its place there too: the
    journey contract says where, so nobody writes it here."""
    found = list(names)
    for row in rows:
        unix, windows = "/".join(row["home_folder"]), "/".join(row["windows_home_folder"])
        if windows != unix:
            found += [windows + name[len(unix):] for name in names if name == unix or name.startswith(unix + "/")]
    return tuple(found)


ROWS = load_contract(Path(__file__).resolve().parents[2])
WATCH = on_windows_too((".claude", ".codex", ".gemini", ".gjc", ".gjc/agent", ".grok", ".hermes", ".omp", ".pi",
                         ".config/opencode", ".local/share/opencode", ".local/state/opencode"), ROWS)
LINK = ".local/bin/claude"
# Configuration and login bytes, never session/history append records.
# Sources and the exact list are kept in docs/VERIFICATION.md.
CONFIGURATION = on_windows_too((
    ".claude/settings.json", ".claude/settings.local.json", ".claude/.credentials.json",
    ".codex/config.toml", ".codex/auth.json", ".codex/hooks.json", ".codex/.credentials.json",
    ".grok/config.toml", ".grok/auth.json", ".grok/trusted_folders.toml", ".grok/mcp_credentials.json",
    ".pi/agent/settings.json", ".pi/agent/models.json", ".pi/agent/auth.json",
    ".pi/agent/oauth.json", ".pi/agent/mcp-auth.json", ".pi/agent/keybindings.json", ".pi/agent/trust.json", ".pi/agent/mcp.json",
    ".omp/agent/config.yml", ".omp/agent/config.yaml", ".omp/agent/models.yml",
    ".omp/agent/settings.json", ".omp/agent/secrets.yml", ".omp/agent/secret-placeholder.key",
    ".hermes/config.yaml", ".hermes/.env", ".hermes/auth.json",
    ".config/opencode/opencode.json", ".config/opencode/opencode.jsonc", ".config/opencode/cli.json",
    ".config/opencode/service.json", ".local/share/opencode/auth.json",
    ".gjc/agent/config.yml", ".gjc/agent/models.yml", ".gjc/agent/mcp.json",
    ".gjc/agent/credential-auto-import-state.json",
), ROWS)


class OperatorWatch:
    """Keep comparison data in memory; publish names and outcomes only."""

    def __init__(self, root, scratch=None, run=None, markers=()):
        self.root, self.scratch, self.run = root, scratch, run
        self.markers = Markers(run, markers, home=root)
        self.copies = []
        self.before = self.snapshot()

    def snapshot(self):
        try:
            return self._snapshot()
        except (OSError, RuntimeError) as error:
            if isinstance(error, ProtectionError):
                raise
            # An OS exception's filename and symlink resolution may be private.
            raise ProtectionError("operator_watch_unreadable") from None

    def _snapshot(self):
        result, entries = {}, 0
        scan_budget = [MAX_CONFIG_FILES, MAX_SCAN_BYTES]
        baseline = getattr(self, "before", {})
        for name in (*WATCH, LINK):
            path = self.root / name
            try:
                info = path.lstat()
            except FileNotFoundError:
                result[name] = None
                continue
            value = {"type": stat.S_IFMT(info.st_mode), "marker": False}
            if path.is_symlink():
                value["target"] = os.readlink(path)
                value["marker"] = self.markers.link(path)
            if name in WATCH and path.is_dir():
                names = []
                old = set((baseline.get(name) or {}).get("entries", ()))
                with os.scandir(path) as children:
                    for child in children:
                        entries += 1
                        if entries > MAX_CONFIG_FILES:
                            raise ProtectionError("operator_watch_entry_budget_exceeded")
                        names.append(child.name)
                        if baseline and child.name not in old:
                            value["marker"] |= self.markers.tree(Path(child.path), scan_budget)
                value["entries"] = sorted(names)
            result[name] = value
        for name in CONFIGURATION:
            path = self.root / name
            target = os.readlink(path) if path.is_symlink() else None
            value, reason = shared_configuration_bytes(path.resolve())
            if reason:
                raise ProtectionError(reason)
            result[name] = {"sha256": value[0].digest if value else None, "target": target,
                            "marker": self.markers.link(path) or bool(value and self.markers.contains(value[1]))}
        result[".claude.json"] = claude_watch.snapshot(self.root, self.markers)
        for name in database_watch.DATABASES:
            result[name] = database_watch.digest(self.root, self.scratch, name, self.copies, self.markers)
        return result

    def compare(self):
        return self.result(self.snapshot())

    def result(self, after):
        failed, external = [], []
        comparisons = {}
        for name, value in after.items():
            marked = bool(value and (value.get("marker") or
                          any(isinstance(row, dict) and row.get("marker") for row in value.values())))
            comparisons[name] = "fail" if marked else "pass"
            if marked:
                failed.append(name)
            elif self.before[name] != value:
                external.append(name)
        return {"items": comparisons, "changed": failed, "external_changes": external}

    def check(self, result=None):
        result = self.compare() if result is None else result
        if result["changed"]:
            raise ProtectionError("operator_watch_run_trace: " + ", ".join(result["changed"]))
        return result


def exception(row, pin):
    """A missing proof preserves the existing operator-HOME route."""
    declaration = row.get("fake_home") or {}
    if declaration.get("status") != "proven":
        return declaration.get("reason", "The adapter declares no private HOME proof.")
    if not pin or pin.get("installer") not in ("npm", "grok", "omp", "agy", "hermes", "gjc"):
        return "contracts/agent-clis.json names no installer for the pinned release."
    if not declaration.get("key_env") or not declaration.get("evidence"):
        return "The adapter declares no API-key environment proof."
    update = declaration.get("auto_update") or {}
    fields = {"environment": ("name", "value"), "config": ("path", "key", "value")}.get(update.get("kind"))
    if not fields or any(not update.get(field) for field in fields):
        return "The adapter declares no auto-update disable policy."
    return None
