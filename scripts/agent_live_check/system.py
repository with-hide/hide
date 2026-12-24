"""How each system spells what the live check and the agent journey run: the
programs, the private home's variables, the controlled PATH, the pane shell's
commands and the launcher scripts they write. The checks themselves are the
same on every system; only these forms differ (docs/VERIFICATION.md, Agent
journey).

The Windows forms follow what the repository already does there: the e2e
fixtures' home and tool PATH (`web/e2e/platform-fixture.ts`) and their pane
shell, cmd.exe named as the engine's default shell with its prompt from PROMPT,
and its commands (`web/e2e/engine-fixture.ts`). The panes Hide makes for an
agent run the shell its own integration names, whatever the engine's default.
"""

import os
from pathlib import Path
import shlex
import shutil
import signal
import stat
import sys
import time

WINDOWS = os.name == "nt"

# The marker each owned pane's prompt prints once its shell is at a prompt.
READY = "LIVE_CHECK_READY>"
PANE_FILE_RELEASE_SECONDS = 5

# Ctrl-C and SIGTERM everywhere; a closed terminal (SIGHUP) on Unix and
# Ctrl-Break (SIGBREAK) on Windows, which has no SIGHUP.
STOP_SIGNALS = (signal.SIGINT, signal.SIGTERM, signal.SIGBREAK if WINDOWS else signal.SIGHUP)


def exe(name):
    """A program's file name on this system."""
    return name + ".exe" if WINDOWS else name


def git():
    """The git the checks run: the system's on Unix, Git for Windows' on Windows."""
    if not WINDOWS:
        return "/usr/bin/git"
    found = shutil.which("git", path=tool_path(None))
    if not found:
        raise FileNotFoundError("git is not installed in ProgramFiles\\Git\\cmd")
    return found


def tool_path(bin_folder):
    """The controlled PATH: `bin_folder` first, then the system's own tools
    and nothing from the account's PATH."""
    if not WINDOWS:
        folders = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
    else:
        system, programs = os.environ.get("SystemRoot"), os.environ.get("ProgramFiles")
        if not system or not Path(system).is_absolute() or not programs or not Path(programs).is_absolute():
            raise FileNotFoundError("Windows needs absolute SystemRoot and ProgramFiles for the controlled PATH")
        folders = [str(Path(system) / "System32"), system, str(Path(system) / "System32/WindowsPowerShell/v1.0"),
                   str(Path(programs) / "Git/cmd")]
    return os.pathsep.join(([str(bin_folder)] if bin_folder else []) + folders)


def home_env(home):
    """The variables that move a program's home to `home`: HOME, and on
    Windows the profile and application-data folders Windows programs read
    instead (hide-platform's `host`)."""
    values = {"HOME": str(home)}
    if WINDOWS:
        values.update(USERPROFILE=str(home), APPDATA=str(Path(home) / "AppData/Roaming"),
                      LOCALAPPDATA=str(Path(home) / "AppData/Local"))
    return values


def temp_env(folder):
    """The variables that name the temporary folder."""
    values = {"TMPDIR": str(folder)}
    if WINDOWS:
        values.update(TEMP=str(folder), TMP=str(folder))
    return values


def cmd_quote(value):
    """`value` as one quoted cmd.exe word. cmd expands % inside quotes too,
    and a quote ends the quoted value, so neither can be carried."""
    value = str(value)
    if any(character in value for character in '"%\r\n'):
        raise ValueError(f"cmd.exe cannot carry {value!r}")
    return f'"{value}"'


def ps_quote(value):
    """`value` as one single-quoted PowerShell word, which expands nothing."""
    return "'" + str(value).replace("'", "''") + "'"


def ps_mark(path):
    """The PowerShell statement that writes `ready` to `path`. .NET's
    WriteAllText lets the controller read the file while it is written, where
    Set-Content's open refuses that read with a sharing violation; a read that
    finds it still empty waits on."""
    return f"[IO.File]::WriteAllText({ps_quote(path)}, 'ready')"


class PaneShell:
    """What an owned pane's shell is told: zsh on Unix, from SHELL with a
    private ZDOTDIR; PowerShell on Windows, the shell the pane holder starts
    there, whose prompt `setup` sets.

    A wait for a line it types measures the shell taking that line, never a
    cost the shell pays once: `ready` pays the program's first start before
    any pane, and on Windows a line calls .NET, never a cmdlet, whose module
    PowerShell finds and loads on first use (docs/adr/0037-device-ssh.md)."""

    def environment(self, home):
        if WINDOWS:
            return {}
        return {"SHELL": "/bin/zsh", "ZDOTDIR": str(home), "skip_global_compinit": "1"}

    def ready(self, owner, env):
        """Starts the shell a pane's holder starts once, before hided starts
        any pane. Windows PowerShell's first start in a CI job took 2 to 11 s
        and a later one half a second (with-hide/hide#3780), and the first
        pane's shell paid it inside the controller's 20 s setup wait, which a
        slow runner passed; zsh pays milliseconds, so Unix starts nothing."""
        if not WINDOWS:
            return
        # PSReadLine is what an interactive pane's shell loads beyond this start.
        owner.run(["powershell.exe", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command",
                   "Import-Module PSReadLine"], env=env, first_start=True)

    def setup(self, path, environment, ready):
        """Writes the file `path` that sets `environment` in the shell, gives
        it the READY prompt on Windows and creates `ready` last, and returns
        the line that reads it. The PTY can accept input before the shell
        reads lines whole, and its line limit can cut a long PATH along with
        the final Enter, so only this short line crosses the PTY."""
        from .protection import write_private
        if not WINDOWS:
            write_private(path, ("\n".join(f"export {name}={shlex.quote(value)}" for name, value in environment.items())
                                 + f"\nprintf ready > {shlex.quote(str(ready))}\n").encode())
            return f". {shlex.quote(str(path))}"
        lines = [f"$env:{name} = {ps_quote(value)}" for name, value in environment.items()]
        lines += [f"function global:prompt {{ {ps_quote(READY + ' ')} }}", ps_mark(ready)]
        write_private(path, ("\r\n".join(lines) + "\r\n").encode())
        # A script block, not the file itself, so no execution policy applies.
        return f". ([scriptblock]::Create([IO.File]::ReadAllText({ps_quote(path)})))"

    def run(self, argv):
        """The line that starts `argv` in the shell."""
        if not WINDOWS:
            return " ".join(shlex.quote(str(value)) for value in argv)
        return "& " + " ".join(ps_quote(value) for value in argv)

    def files(self):
        """(name, bytes) the private home holds for the shell."""
        if WINDOWS:
            return []
        # A login shell's global profile can reorder the inherited PATH
        # (macOS path_helper does). Save each pane's incoming path before
        # that profile, including the controller's own provider directory,
        # and restore it before any command resolves an installed CLI.
        return [(".zshenv", b"journey_pane_path=$PATH\n"),
                (".zshrc", ("export PATH=${journey_pane_path:?missing pane PATH}\n"
                            "unset journey_pane_path\n"
                            f"skip_global_compinit=1\nPS1='{READY} '\n").encode())]

    def program(self, argv, output, error, status):
        """Runs `argv` with separate output streams and writes its exit status last."""
        if not WINDOWS:
            command = " ".join(shlex.quote(str(value)) for value in argv)
            return (f"{command} > {shlex.quote(str(output))} 2> {shlex.quote(str(error))}; "
                    f"printf '%s' \"$?\" > {shlex.quote(str(status))}")
        # Windows PowerShell rewrites a redirected native program's output as
        # UTF-16, so the redirection is cmd.exe's, from a file beside the
        # status that PowerShell runs. In a batch file `%%` is one `%`, so
        # `call echo %%errorlevel%%` reads the status when it runs, not when
        # the line is parsed.
        from .protection import write_private
        command = " ".join(cmd_quote(value) for value in argv)
        script = status.with_name(status.name + ".cmd")
        write_private(script, (f"@{command} > {cmd_quote(output)} 2> {cmd_quote(error)} & "
                               f">{cmd_quote(status)} call echo %%errorlevel%%\r\n").encode())
        return f"& {ps_quote(script)}"

    def read_variable(self, name, source, ready):
        """Sets `name` in the shell, for what it starts later, from the first
        line of `source`, then creates `ready`."""
        if not WINDOWS:
            return (f"IFS= read -r {name} < {shlex.quote(str(source))}; export {name}; "
                    f"printf 'ready' > {shlex.quote(str(ready))}")
        return f"$env:{name} = [IO.File]::ReadAllText({ps_quote(source)}).Trim(); {ps_mark(ready)}"


def remove_pane_files(*paths):
    """Release only the pane transport's files, including a cmd redirection
    whose contents became readable just before its writer closed the handle.
    Windows sharing/lock violations may clear; every other error fails now.
    Cleanup gets its own five-second bound even after the run was cancelled.
    """
    from .processes import ProcessError
    original = sys.exception()
    failures = []
    end = time.monotonic() + PANE_FILE_RELEASE_SECONDS
    for path in paths:
        while True:
            try:
                path.unlink(missing_ok=True)
                break
            except OSError as error:
                if getattr(error, "winerror", None) not in (32, 33):
                    failures.append(error)
                    break
                remaining = end - time.monotonic()
                if remaining <= 0:
                    failures.append(ProcessError("pane_file_release_timeout"))
                    break
                time.sleep(min(0.05, remaining))
    if failures:
        if original is not None:
            raise ProcessError(f"{original}; pane_file_cleanup_failed: {failures[0]}") from original
        raise failures[0]


def launcher(path, argv, *, environment=(), unset=(), keep=(), within=None):
    """Writes the program `path` names, which runs `argv` with the caller's
    arguments after it in `environment` and without the variables `unset`:
    a `/bin/sh` script on Unix, a `.cmd` file beside it on Windows. A
    variable of `keep` its caller set to a path in the folder `within` is
    kept as set, whatever `environment` and `unset` say: a start with a
    profile names the account it runs in so. Returns the program's path."""
    from .protection import write_private
    environment = dict(environment)
    keep = list(keep) if within is not None else []
    if not WINDOWS:
        prefix = shlex.quote(str(within).rstrip("/") + "/") if keep else ""
        lines = ["#!/bin/sh", *(f'hide_kept_{name}="${{{name}-}}"' for name in keep),
                 *("unset " + name for name in unset)]
        if environment:
            lines.append("export " + " ".join(f"{key}={shlex.quote(value)}" for key, value in environment.items()))
        lines.extend(f'case "$hide_kept_{name}" in {prefix}*) {name}="$hide_kept_{name}"; export {name};; esac'
                     for name in keep)
        lines.append("exec " + " ".join(shlex.quote(str(value)) for value in argv) + ' "$@"')
        write_private(path, ("\n".join(lines) + "\n").encode())
        path.chmod(0o700)
        return path
    target = path.with_name(path.name + ".cmd")
    prefix = str(within).rstrip("\\") + "\\" if keep else ""
    lines = ["@echo off", *(f'set "hide_kept_{name}=%{name}%"' for name in keep),
             *(f"set {cmd_quote(name + '=')}" for name in unset),
             *(f"set {cmd_quote(f'{key}={value}')}" for key, value in environment.items()),
             # cmd expands a line as it reads it, and a substring of a
             # variable that is not set leaves its `%`s behind and breaks the
             # line; the jump leaves the line unread then.
             *(line for name in keep for line in (
                 f"if not defined hide_kept_{name} goto hide_kept_{name}_done",
                 f'if /i "%hide_kept_{name}:~0,{len(prefix)}%"=={cmd_quote(prefix)} set "{name}=%hide_kept_{name}%"',
                 f":hide_kept_{name}_done")),
             # The last line: its exit status is the file's, and a program
             # that is itself a .cmd (an npm install's) takes over the run.
             " ".join(cmd_quote(value) for value in argv) + " %*"]
    write_private(target, ("\r\n".join(lines) + "\r\n").encode())
    return target


def same_path(spelled, path):
    """Whether `spelled`, a path as Hide or the engine answers it (`/` between
    names on every system), names `path`: on Windows either slash and either
    case name the same folder, so a string comparison with `str(path)` never
    matches there."""
    return isinstance(spelled, str) and bool(spelled) and Path(spelled) == Path(path)


def remove_tree(path):
    """Removes a folder the run made. Windows refuses to delete a read-only
    file, which Git makes of every object it writes, so there each one is
    made writable first."""
    if not WINDOWS:
        shutil.rmtree(path)
        return

    def writable(function, name, _error):
        os.chmod(name, stat.S_IWRITE)
        function(name)
    shutil.rmtree(path, onexc=writable)
