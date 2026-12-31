// A letter an agent writes in its own shell arrives as it was written, on the
// core's own engine and an isolated hided: the agent puts the text in a file
// and sends it with `hide letter send --body-file`. Windows PowerShell 5.1,
// the shell of an agent on a Windows machine with no newer one, starts a
// program without the double quotes of its arguments and writes a file with a
// byte order mark, which no unit test of `hide` can show
// (`hided/src/text_file.rs` tests the forms, this the shell that writes them).

import { expect, test } from "@playwright/test";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { fixtureExecutable } from "./platform-fixture";

test.describe.configure({ timeout: 180_000 }); // wait-ok: the daemon, the two agents it starts and the shell the letter is sent from have all started and answered

const BODY = `The test "a b" fails: say "no"

둘째 줄: 'x' $HOME \`z\` 100% {"key":"값"} -- --now`;

/** The shell an agent runs its commands in, and the lines the guide gives it for a letter: a file of its own, then the send. */
function shellSending(hide: string): { program: string; args: string[] } {
  const send = "letter send parent --intent whole --kind progress --body-file";
  return process.platform === "win32"
    ? { program: "powershell.exe", args: ["-NoProfile", "-NonInteractive", "-Command", `$f = New-TemporaryFile\n@'\n${BODY}\n'@ | Set-Content -Encoding utf8 $f\n& '${hide}' ${send} $f`] }
    : { program: "/bin/sh", args: ["-c", `f=$(mktemp)\ncat > "$f" <<'EOF'\n${BODY}\nEOF\n'${hide}' ${send} "$f"`] };
}

// @platform: the shell and the way a process is given its arguments are the system's.
test("a letter with quotes, line breaks and Korean arrives as the agent's shell wrote it", { tag: "@platform" }, async () => {
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "letter-file");
    const [parent, child] = fixture.panes;
    const { program, args } = shellSending(path.resolve("..", "target", "debug", fixtureExecutable("hide")));
    const sent = await fixture.runAs(child)(args, { program });
    const id = /"id":"(letter-[^"]+)"/.exec(sent.out)?.[1];
    expect(id, sent.out).toBeTruthy();
    const shown = await fixture.runAs(parent)(["letter", "show", id!]);
    expect((JSON.parse(shown.out) as { value: { body: string } }).value.body).toBe(BODY);
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});
