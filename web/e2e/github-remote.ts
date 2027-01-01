import { execFileSync } from "node:child_process";

/**
 * `git init` in `repo` with a remote naming the GitHub repository the specs'
 * fake `gh` programs answer for (`acme/repo`), as a real checkout has one:
 * `hided` answers a checkout whose remotes name no GitHub repository "no
 * GitHub remote" without asking `gh`. The remote is called `github`, so a
 * fixture's own `origin`, a local bare repository it measures branches
 * against, stays as it was.
 */
export function initGithubRepository(repo: string): void {
  execFileSync("git", ["-c", "init.defaultBranch=main", "init"], { cwd: repo, stdio: "ignore" });
  execFileSync("git", ["remote", "add", "github", "https://github.com/acme/repo.git"], { cwd: repo, stdio: "ignore" });
}

/**
 * Lines of a fake `gh` script that answer the advisory poll's reads of the
 * open pull request list the way GitHub does when nothing changed
 * (`docs/status-model/github-status.md`, the advisory poll): the first
 * conditional read gets 200 with an entity tag, every later one sends that
 * tag back and gets 304, and the list's digest is read once. The poll then
 * reports no change, and the spec's own reads stay the only ones. A fake that
 * refuses these reads pauses the poll, and the core marks a paused project's
 * pull requests stale on its next pass, about fifteen seconds after the window
 * attached (`Runtime::note_poll_held`), so a spec that reads the reading state
 * (`GitHub read incomplete` against `GitHub read failed`) would pass or fail
 * by how fast it ran. The poll also reads the checks of an open pull request
 * whose checks are unfinished; a fake with one answers those reads itself.
 */
export const GH_POLL_ANSWERS = `{
  const poll = process.argv.slice(2);
  const tag = '"e2e-unchanged"';
  if (poll[0] === "api" && poll[1] === "-i") {
    if (poll[2] === "-H" && poll[3] === "If-None-Match: " + tag) { process.stderr.write("gh: HTTP 304\\n"); process.exit(1); }
    process.stdout.write("HTTP/2.0 200 OK\\r\\nEtag: " + tag + "\\r\\n\\r\\n");
    process.exit(0);
  }
  if (poll[0] === "api" && poll[1] === "--jq" && (poll[3] ?? "").endsWith("/pulls?state=open&per_page=100")) { process.stdout.write("[]\\n"); process.exit(0); }
}
`;
