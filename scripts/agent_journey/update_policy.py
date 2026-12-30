"""An agent's own update check, off in the accounts the journey starts it in.

The journey measures the CLI versions contracts/agent-clis.json pins, so an
agent that updates itself, or asks whether to, is no longer the measured one
or no longer at its composer. How each agent's check is turned off is its
adapter's declaration (`auto_update` in contracts/agent-journey.json), and
this is the one place that applies it: every route calls it, the keyless
ones (fake_lane.py) and the signed-in one (local.py, `update_check`), and
none writes a switch of its own.
"""

import json

from agent_live_check.protection import ProtectionError, write_private
from agent_live_check.system import WINDOWS


def environment(update):
    """The variables that turn the check off, for a declaration that is one."""
    return {update["name"]: update["value"]} if update["kind"] == "environment" else {}


def config_file(update, home):
    """The file of the default account under `home` that holds the switch, for
    a declaration that is a key in one."""
    return home / (update.get("windows_path") if WINDOWS and update.get("windows_path") else update["path"])


def apply(update, home, path=None):
    """Turns the check off before any CLI starts and returns the variables
    its starts carry for it: none for a declaration that is a key in a
    configuration file, which is written in the default account under
    `home`, or in the file `path` names, the same file of a profile's own
    account. The file is there already: a route that names one nothing
    wrote fails here, not at a start that still asks."""
    if update["kind"] == "environment":
        return environment(update)
    path = path or config_file(update, home)
    text = path.read_text()
    replacement = path.with_suffix(path.suffix + ".next")
    if path.suffix == ".toml":
        # Root TOML values must precede every table of the file.
        write_private(replacement, (f'{update["key"]} = {update["value"]}\n' + text).encode())
    elif path.suffix == ".json":
        data = json.loads(text)
        data[update["key"]] = json.loads(update["value"])
        write_private(replacement, json.dumps(data).encode())
    elif path.suffix in (".yml", ".yaml"):
        write_private(replacement, (f'{update["key"]}: {update["value"]}\n' + text).encode())
    else:
        raise ProtectionError("unsupported_update_config_format")
    replacement.replace(path)
    return {}
