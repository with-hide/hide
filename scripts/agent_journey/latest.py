"""Each agent CLI's latest release, read from where its installer reads it,
so the nightly's agent canary measures what an operator installing today gets.

Every source is the one the vendor's own installer asks: npm's `latest`
dist-tag for an npm row, Grok's `stable` channel pointer, omp's latest
GitHub release, agy's manifest of each system CI installs it on, whose
file and sha512 the row records, and Hermes's latest GitHub release, whose
commit and install scripts the row records, as the pin does
(contracts/README.md). A
source that does not answer a version fails the whole table rather than
leaving a row at its pin, which would read as measured, and the failure
names the source.
"""

import hashlib
import http.client
import json
import os
import re
import shutil
import subprocess
import urllib.request

from . import clis

GROK_CHANNEL = "https://x.ai/cli/stable"
GITHUB_API = "https://api.github.com/"
OMP_LATEST = f"{GITHUB_API}repos/can1357/oh-my-pi/releases/latest"
GJC_LATEST = f"{GITHUB_API}repos/Yeachan-Heo/gajae-code/releases/latest"
HERMES_REPOSITORY = f"{GITHUB_API}repos/NousResearch/hermes-agent"
HERMES_SCRIPT = "https://raw.githubusercontent.com/NousResearch/hermes-agent/{commit}/scripts/{name}"
# The token GitHub's API is asked with. The nightly passes its job's own, so
# omp's read counts against that token rather than the anonymous limit of 60
# an hour a hosted runner's address shares with every other job behind it
# (nightly of 2026-12-04, #3662). Without one, as on an operator's machine,
# GitHub is asked anonymously; no other source is ever sent it.
GITHUB_TOKEN = "GH_TOKEN"
# install.sh and install.ps1 ask the manifest of the machine's platform, by
# the names `clis.AGY_SYSTEMS` gives the systems CI installs agy on.
AGY_MANIFESTS = {system: f"https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{name}.json"
                 for system, name in zip(clis.AGY_SYSTEMS, ("darwin_arm64", "linux_amd64", "windows_amd64"))}
VERSION = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$")
# The fields of a row that name one release, those `latest` answers: its
# version, for agy each system's file and sha512, and for Hermes its commit
# and its install scripts' sha256. The canary's record
# keeps them for the release it measured, so the weekly `agent pins` job
# writes that same release over a pin (scripts/agent-cli-pins.py).
RELEASE = ("version", "files", "commit", "scripts")


class SourceError(Exception):
    pass


def fetch(url):
    headers = {"User-Agent": "hide-agent-canary"}
    token = os.environ.get(GITHUB_TOKEN)
    if token and url.startswith(GITHUB_API):
        headers["Authorization"] = f"Bearer {token}"
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60) as answer:
            return answer.read().decode()
    except (OSError, ValueError, http.client.HTTPException) as error:
        raise SourceError(f"{url}: {error}") from error


def fetch_json(read, url):
    text = read(url)
    try:
        return json.loads(text)
    except ValueError as error:
        raise SourceError(f"{url} answered no JSON: {error}") from error


def checked(kind, version):
    version = (version or "").strip().removeprefix("v")
    if not VERSION.match(version):
        raise SourceError(f"{kind}: its release source answered {version!r}, not a version")
    return version


def npm_latest(package):
    program = shutil.which("npm")
    if not program:
        raise SourceError("npm is not on PATH")
    found = subprocess.run([program, "view", f"{package}@latest", "version"], capture_output=True, text=True,
                           timeout=120)
    if found.returncode:
        raise SourceError(f"npm view {package} exited {found.returncode}: {found.stderr.strip()[:200]}")
    return found.stdout


def latest(kind, row, read=fetch, npm=npm_latest):
    """The fields of `row` that name the latest release of the CLI it installs."""
    installer = row["installer"]
    if installer == "npm":
        return {"version": checked(kind, npm(row["package"]))}
    if installer == "grok":
        pointer = read(GROK_CHANNEL).strip()
        return {"version": checked(kind, pointer.splitlines()[0] if pointer else "")}
    if installer == "omp":
        return {"version": checked(kind, fetch_json(read, OMP_LATEST).get("tag_name"))}
    if installer == "gjc":
        return {"version": checked(kind, fetch_json(read, GJC_LATEST).get("tag_name"))}
    if installer == "agy":
        return agy_latest(kind, read)
    if installer == "hermes":
        return hermes_latest(kind, read)
    raise SourceError(f"{kind}: no latest source for the installer {installer!r}")


def agy_latest(kind, read):
    """agy's version and, for each system, the file and sha512 its manifest names."""
    manifests = {system: fetch_json(read, url) for system, url in AGY_MANIFESTS.items()}
    versions = {checked(kind, manifest.get("version")) for manifest in manifests.values()}
    if len(versions) != 1:
        raise SourceError(f"{kind}: its manifests name more than one release: {sorted(versions)}")
    files = {}
    for system, manifest in manifests.items():
        if not manifest.get("url") or not manifest.get("sha512"):
            raise SourceError(f"{kind}: the {system} manifest names no url and sha512")
        files[system] = {"url": manifest["url"], "sha512": manifest["sha512"].lower()}
    return {"version": versions.pop(), "files": files}


def hermes_latest(kind, read):
    """Hermes's version, the commit its release names and the sha256 of each
    install script there."""
    tag = fetch_json(read, f"{HERMES_REPOSITORY}/releases/latest").get("tag_name")
    version = checked(kind, tag)
    commit = fetch_json(read, f"{HERMES_REPOSITORY}/commits/{tag}").get("sha") or ""
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise SourceError(f"{kind}: its release {tag} names no commit")
    scripts = {name: hashlib.sha256(read(HERMES_SCRIPT.format(commit=commit, name=name)).encode()).hexdigest()
               for name in clis.HERMES_SCRIPTS}
    return {"version": version, "commit": commit, "scripts": scripts}


def release(row):
    """The fields of a table row that name its release."""
    return {field: row[field] for field in RELEASE if field in row}


def latest_table(rows, read=fetch, npm=npm_latest):
    """`rows` with each release replaced by its latest."""
    return {kind: {**row, **latest(kind, row, read, npm)} for kind, row in rows.items()}

