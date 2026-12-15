#!/usr/bin/env python3
"""Keep a macOS verification attached to its caller, including the build lock wait."""
import argparse
from pathlib import PurePosixPath
import re
import shlex
import subprocess
import sys
import uuid

# Ask the same host again only for its boot session, never to repeat the build.
# A lost SSH connection alone cannot say whether the remote command stopped.
BOOT = "sysctl -n kern.bootsessionuuid"
REMOTE = r'''
set -eu
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
cd "$1"
lock=$2
boot=$3
head=$4
wait=$5
shift 5
test "$(sysctl -n kern.bootsessionuuid)" = "$boot" || { echo 'host restarted before lock' >&2; exit 1; }
df -h .
check_source() {
    actual=$(git rev-parse HEAD)
    changes=$(git status --porcelain)
    if [ "$actual" != "$1" ] || [ -n "$changes" ]; then
        echo "remote checkout changed or dirty, expected $1" >&2
        exit 1
    fi
}
# Refuse stale work before queueing. Recheck inside the lock in case it changed while waiting.
check_source "$head"
job="$(date -u +%Y%m%dT%H%M%SZ)-$$"
echo "job=$job state=waiting lock_pid=$$ commit=$head wait_seconds=$wait" >&2
# exec keeps this PID while lockf waits and while it supervises the check.
exec lockf -k -t "$wait" "$lock" bash -eu -c "$(declare -f check_source)"'
    head=$1
    job=$2
    shift 2
    check_source "$head"
    echo "job=$job state=running pid=$$ commit=$head time=$(date -u +%FT%TZ)" >&2
    bash scripts/verify-cargo.sh "$@" </dev/null || {
        status=$?
        # Reserve EX_TEMPFAIL for lockf so a failed command cannot look unstarted.
        if [ "$status" = 75 ]; then echo "job=$job state=failed exit=75" >&2; exit 1; fi
        exit "$status"
    }
    check_source "$head"
    echo "job=$job state=passed commit=$head time=$(date -u +%FT%TZ)" >&2
' verify "$head" "$job" "$@"
'''


def boot_session(ssh):
    reply = subprocess.run([*ssh, BOOT], stdout=subprocess.PIPE, text=True, timeout=30)
    if reply.returncode:
        raise RuntimeError("could not read the remote boot session")
    try:
        return str(uuid.UUID(reply.stdout.strip())).upper()
    except ValueError as error:
        raise RuntimeError("invalid remote boot session") from error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", required=True, help="SSH host of the macOS builder")
    parser.add_argument("--checkout", required=True, help="absolute path of a private, clean Git checkout")
    parser.add_argument("--lock", required=True, help="absolute path of the builder's existing shared lock")
    parser.add_argument("--commit", required=True, help="full commit ID to verify")
    parser.add_argument("--wait-seconds", type=int,
                        help="seconds to wait for the lock (0 to 3600, default 15 for fmt-check and 3600 otherwise)")
    parser.add_argument("lane", choices=["check", "clippy", "fmt-check", "lint", "test", "test-scoped", "nextest", "build", "cli"])
    parser.add_argument("args", nargs=argparse.REMAINDER)
    opts = parser.parse_args()
    wait = opts.wait_seconds
    if wait is None:
        wait = 15 if opts.lane == "fmt-check" else 3600
    if not 0 <= wait <= 3600:
        parser.error("--wait-seconds must be between 0 and 3600")
    if not all(PurePosixPath(path).is_absolute() for path in (opts.checkout, opts.lock)):
        parser.error("use absolute remote paths for the checkout and shared lock")
    if not re.fullmatch("[0-9a-f]{40}", opts.commit):
        parser.error("give the full commit ID")
    ssh = ["ssh", "-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10",
           "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3",
           "-o", "ControlPath=none", "--", opts.host]
    try:
        before = boot_session(ssh)
        command = shlex.join(["bash", "-s", "--", opts.checkout, opts.lock, before,
                             opts.commit, str(wait), opts.lane, *opts.args])
        status = subprocess.run([*ssh, command], input=REMOTE, text=True).returncode
        if status == 0:
            return 0
        if status == 75:
            print(f"shared lock unavailable after {wait}s. Check not run. Continue independent work "
                  "or set --wait-seconds before the lane to queue longer.", file=sys.stderr)
            return status
        if status != 255 and status > 0:
            print(f"remote verification did not pass (exit {status})", file=sys.stderr)
            return status
        if boot_session(ssh) != before:
            print("builder restarted, result lost. Verify the checkout before rerunning.", file=sys.stderr)
            return 1
        print("connection lost, result unknown. Check the remote job before rerunning.", file=sys.stderr)
    except (OSError, RuntimeError, subprocess.TimeoutExpired) as error:
        print(f"{error}. No confirmed result. Check the builder before rerunning.", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
