"""The Python every command of the daily runner runs under (daily.py).

The runner's code needs Python 3.12, the version CI runs the journey with,
while `python3` in an SSH command on macOS is the system's 3.9, under which
`status` read over SSH failed with only `failed: TypeError` (2026-12-01).
The account's LaunchAgent names the interpreter `setup` ran under, and every
other command of the runner hands itself to that one when an older Python
starts it, so `request` and `status` work from any `python3`; with no
LaunchAgent to name one, an older Python refuses and says what it needs.

An older Python reads this module, so it keeps to the syntax of 3.9.
"""

import os
from pathlib import Path
import plistlib
import sys

FLOOR = (3, 12)
LABEL = "dev.withhide.agent-journey"


def launch_agent(home=None):
    return Path(home or Path.home()) / "Library/LaunchAgents" / f"{LABEL}.plist"


def runner_command(script, home=None):
    """The interpreter and its options the account's LaunchAgent starts
    `script` with (`daily.plist`), or None when there is no such LaunchAgent."""
    try:
        with open(launch_agent(home), "rb") as stream:
            arguments = plistlib.load(stream)["ProgramArguments"]
    except (OSError, KeyError, TypeError, ValueError, plistlib.InvalidFileException):
        return None
    if not isinstance(arguments, list) or not all(isinstance(part, str) for part in arguments):
        return None
    script = os.path.realpath(script)
    for index, part in enumerate(arguments):
        if index and os.path.realpath(part) == script:
            return arguments[:index]
    return None


def handoff(argv, version=None, executable=None, home=None, execv=os.execv):
    """Under an older Python, starts `argv` (the script and its arguments)
    under the LaunchAgent's interpreter instead, which does not return, or
    answers the refusal to print when there is none that starts."""
    version = tuple((version or sys.version_info)[:2])
    if version >= FLOOR:
        return None
    command = runner_command(argv[0], home)
    if command and os.path.realpath(command[0]) != os.path.realpath(executable or sys.executable):
        try:
            return execv(command[0], [*command, *argv])
        except OSError:
            pass
    return (f"agent-journey-daily: needs Python {FLOOR[0]}.{FLOOR[1]} or newer, and the journey account's "
            f"LaunchAgent names none that starts (run `setup` with one); this is Python {version[0]}.{version[1]}")
