# Picking the check, probing a real agent and a device check

- Code: `scripts/verify-cargo.sh`, `desktop/e2e/status-page.spec.ts`, `desktop/e2e/packaged-window.spec.ts`, `desktop/e2e/device-home.ts`, `desktop/e2e/remote-workspace.spec.ts`, `desktop/e2e/device-kit.spec.ts`
- Index: [VERIFICATION.md](../VERIFICATION.md)

## Pick the check by the claim

A claim is verified by the check that observes what a caller of the behavior observes; a green `verify` proves only the lanes it ran.

| The change claims | Check | Owner |
| --- | --- | --- |
| Core state, a runtime event, an engine fixture, the hided wire | `bash scripts/verify-cargo.sh test` | [CONTRIBUTING.md: CI gates](../../CONTRIBUTING.md#ci-gates) |
| Local mailbox intake, safe doorbells, durable watches and activity privacy | Named library checks plus actual isolated runtime observations | [delivery.md: Verification](../delivery.md#verification) |
| Web or desktop logic that needs no window | `bash scripts/verify-web.sh` | [CONTRIBUTING.md: CI gates](../../CONTRIBUTING.md#ci-gates) |
| A flow a user performs in the web shell | `bash scripts/verify-web.sh web build` then `bash scripts/verify-web.sh web e2e` | [Before an e2e run](native-qa.md#before-an-e2e-run) |
| A desktop app behavior: window, menu, native view, relaunch, a daemon that goes away | `bash scripts/verify-web.sh desktop e2e --grep-invert @needs-focus` | [BUILD.md: The desktop app](../BUILD.md#the-desktop-app) |
| A file the desktop host loads from its own bundle (the status page) | `desktop/e2e/status-page.spec.ts` with `HIDE_E2E_PACKAGED_APP` naming a package | [ARCHITECTURE.md: The desktop host](../ARCHITECTURE.md#the-desktop-host) |
| A browser display | The commands in its guide | [BROWSER_DISPLAYS.md: Verification](../BROWSER_DISPLAYS.md#verification) |
| A screen matches its approved design | Gallery or isolated candidate captures under the approved conditions | [DESIGN_WORKFLOW.md](../DESIGN_WORKFLOW.md#visual-review) |
| Responsiveness, rendering, CPU, or memory | The layered procedure | [PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md) |
| The installed app carries the fix | A rebuilt package, then the identity checks | [dev-runtime.md](../dev-runtime.md), [INSTALL.md](../INSTALL.md#verify-the-installed-app) |
| A remote device's behavior | A private daemon and device home | [A device check](#a-device-check) |
| Each supported agent works end to end in Hide, with no login | `python3 scripts/agent-journey-check.py --fake-model`, or the fake model lane on CI | [Agent journey](journey.md#agent-journey) |
| Each supported agent works end to end in Hide, signed in | The journey account's run on the commit, asked over SSH (`agent-journey-daily.py request --commit <sha>`, then `status`), never a run on your own Mac's logins | [The daily real-login journey](journey-modes.md#the-daily-real-login-journey) |
| Anything the rows above cannot reach yet | Manual QA on an isolated candidate | [Manual native QA](native-qa.md#manual-native-qa) |

The desktop e2e runs the app from plain files, so it cannot see what only a package does: the status page loaded from `app.asar` under the shipped fuses failed in every package while every e2e passed, so a claim about a file the host loads from its own bundle is proven by a package, not by the dev build.

Run the Rust lanes through `scripts/verify-cargo.sh`, never a bare `cargo test` from an agent's pane: a pane an operator's own Herdr runs carries `HERDR_SOCKET_PATH`, and on 2026-10-02 two daemon tests followed the operator's live Herdr with the real HOME, where the label worker reads the operator's conversations, because the core then took that variable over the socket a test handed it; the core no longer does, it takes its home from hided rather than from the process `HOME`, and the script clears every `HERDR_*` variable first. A Hide pane carries the same kind of handle to the operator's Hide (`HIDE_STATE_DIR`, `HIDE_CAP_REF`, `HIDE_PANE_ID`, `HIDE_INSTALL`, `HIDE_INSTALL_CLI`), and from a pane a bare run failed 104 `hide-kit` tests that read the operator's running daemon (with-hide/hide-private#650); the script clears every `HIDE_*` variable that is not an input a build or a test is given, and a test run's git reads none of the account's settings ([TESTING.md: Run through the entry point](../TESTING.md#writing-a-rust-test), rule 10).

For a file-persistence claim, run the platform's public contract and OS fault regressions through `bash scripts/verify-cargo.sh test-scoped -p hide-platform` on each supported system.
The durable writer's regressions observe returned phases and causes, installed bytes and identity, retained cleanup residue, and the private access every durable file gets; unit faults are scoped to the test thread at the OS boundary and exercise the public writer without replacing owned helpers.
A readable file alone proves no durable acknowledgement, and a file-parent barrier does not prove persistence of a newly created ancestor chain or recovery of the caller's state after an uncertain replacement.
The public bootstrap regressions check the 64-component bound, refusal of escape and untrusted paths, retained partial chains after real mkdir or barrier failure, and recovery that checks existing levels again; the supplied ancestor's established durability remains a caller precondition.
On Windows they also show which ancestor the chain passes over: one the account neither owns nor may add to, never one whose flush failed.
The same scoped platform lane exercises guarded launches and captures against real children: stdin payload, both output streams, 64 KiB and 1 MiB limits, inherited-pipe timeout, abrupt owner death with a helper outside its group, and repeated work returning the descendant count to its baseline.
Capture failures must preserve their primary outcome and report unconfirmed cleanup while retaining ownership; local platform timing checks alone do not prove a consumer's complete 1.85-second deadline or native behavior on another operating system.
Existing-anchor regressions establish the canonical chain with real barriers before creating sibling home and state directories, reject links and untrusted leaves without mutation, and preserve identity through a reported barrier failure and explicit recovery that checks the existing chain again.
Windows's pre-mutation `Unsupported` is fail-closed interim behavior, not cross-OS bootstrap completion, and callers must not become ready without an established parent-chain boundary.

A configured nightly matrix proves no executed job, native input or package launch by itself.
Record the actual head, attempt, job URLs, failures and skips; a package smoke with a private HOME or simulated hook does not prove a physical IME, an operator PATH or a real agent session.
The macOS package job (nightly, and a pull request's `package` lane) extracts and checks the actual archive, then runs the existing isolated install-kit and packaged-app tests.
The Windows/Linux package lanes check the real archive's headless daemon/kit behavior, and the Windows lane also opens the unpacked `hide.exe` with its window and keeps a screenshot of the shell it draws (`desktop/e2e/packaged-window.spec.ts`); physical input, and the Linux package's window, still need device evidence.

`hide-platform/tests/it/process.rs` exercises `run_to_end` with a real parent that starts a same-group helper inheriting both outputs and exits 0.
The call must return the parent's code and both markers within the original five-second deadline, with the helper gone; test recovery is armed with that helper's identity before its parent exits.
This regression checks process and pipe ownership, not a native app window or Unix crash containment.

CI retries a failed e2e or Rust test once, so a green lane can hide a test whose first attempt failed.
The `Report flaky and failed tests` step and the open `quarantine` issues say which; read them before claiming a flow verified, and treat a flaky test as unproven ([TESTING.md](../TESTING.md#flaky-tests) owns the policy).

A scenario someone would check by hand becomes a spec when it can; [TESTING.md](../TESTING.md) says how to write it.
Ordinary renderer specs send input through Playwright.
Desktop specs tagged `@needs-focus` can take foreground focus and use system input, so follow [the foreground restrictions](native-qa.md#before-an-e2e-run).
Manual QA covers what a spec cannot reach yet, and the pull request's Evidence says the check was manual.

## Probing a real agent

A probe runs the agent the operator signed in, on the operator's account, so it can reach the operator's files and the vendor.

- Never run a real agent with a changed `HOME` that does not reach its sign-in.
  agy finds its keychain sign-in through `HOME`'s `Library/Keychains`: without it, agy lost its sign-in and opened a Google sign-in window in the operator's browser on every run (2026-10-16).
  Isolate with the real `HOME` and a scratch working folder, or, for agy, link the changed `HOME`'s `Library/Keychains` to the operator's, as the journey's [local mode](journey-modes.md#local-mode-macos) does (agy 1.5.18, 2026-11-28).
- Never pass an agent's skip-permissions flag in a probe.
  With agy's `--dangerously-skip-permissions` its model opened files outside the scratch folder and sent them to the vendor (2026-10-16).
- A capture hook records the names of environment variables, never their values.
  A capture once wrote a key's value into its record (2026-10-16).
- Back up every file of the agent's the probe may write and restore it byte for byte afterwards.

## A device check

`desktop/e2e/remote-workspace.spec.ts` covers remote routes and `desktop/e2e/device-kit.spec.ts` the install kit against an isolated SSH server; a check against a real device is for what those specs cannot reach.
That server logs in as the account running the suite and connecting with consent installs Hide's kit there, so its sessions must get a private `HOME` (`SetEnv` in its config); `desktop/e2e/device-home.ts` describes the setup and refuses to register a device until it has proved both.
`SetEnv` reaches the commands a session runs but not its SFTP, which spells `~/` from the account's own home, so the consent folders (`HIDE_HOST_HELPER_ROOT`, `HIDE_HOST_CLI_DIR`) must be absolute paths inside the private `HOME`: on 2026-10-09 a probe that kept the `~/` defaults uploaded its helper into the real account's `~/.hide/host-helper` while its commands ran in the private one.

- Drive the device from a private hided: the web e2e fixtures `startEngine` and `startHided` with the fixture home's `.ssh` linked to the operator's, because hided resolves the alias from `$HOME/.ssh/config`.
- Register the device with `register_device` and `host_consent: false`, which installs no helper and no kit on the device; a check that needs the kit there needs a private `HOME` on the device too.
- A device is named by its machine's own id once it first connects ([ARCHITECTURE.md](../ARCHITECTURE.md#a-devices-id)), so read it back by its alias, not by an id you chose; an isolated sshd on the candidate's own Mac is that same machine and is refused as it, so give each alias its own id with `SetEnv HIDE_MACHINE_ID=<id>` in the client config and `AcceptEnv HIDE_MACHINE_ID` in the server's (`desktop/e2e/device-home.ts`).
- On a device you cannot give a private `HOME` through its sshd (a shared Windows PC, whose OpenSSH config is the operator's), start the candidate with `HIDE_DEV_DEVICE_HOME` naming a home of its own on the device, `~/` and a path below the account's home or an absolute device path (`C:/...` on Windows).
  From then on `~/` in the consent folders means that home, so leave `HIDE_HOST_HELPER_ROOT` and `HIDE_HOST_CLI_DIR` at their defaults (`~/.hide/host-helper`, `~/.local/bin`); a value that names the device home again nests it inside itself.
  The device's start script makes that folder private where it is missing and starts the helper with it as `HOME`, and on Windows as `USERPROFILE` and `HOME` with `APPDATA`, `LOCALAPPDATA`, `TEMP` and `TMP` made inside it, clears every variable that would move a folder elsewhere (`hide_host::serve::HOME_FOLDER_VARIABLES`: `HIDE_STATE_DIR`, the `XDG_*` base folders, `CLAUDE_CONFIG_DIR`, `CURSOR_CONFIG_DIR`, `ZDOTDIR`), whatever the account's environment set them to, and sets each agent's declared home variable to its folder inside that home (`agent_home_variables`, today `CODEX_HOME=<home>/.codex`: on 2026-11-04 Codex 0.166 in a Windows candidate's pane ignored `USERPROFILE`, read the real profile's `.codex` and wrote a trust table into its `config.toml`); the helper reads its home only through `hide_platform::host::home_dir`, so the candidate's kit (hook files, `~/.hide/kit`, the `hide` command), node state, sessions, pane holders and the programs in its panes never meet the account's own.
  On 2026-11-04 a helper that read `HOME`, which Windows OpenSSH sets beside `USERPROFILE`, installed three candidates' kits into the shared PC's real profile and replaced the operator's hook entries there; `kit::tests::every_kit_location_follows_the_home_the_platform_names` now runs in the Windows lane, with every variable but the cleared ones naming the account's folders, and both start scripts' tests start the helper with each cleared variable and each agent home variable set to the account's folder and check the helper sees none of the former and every agent home inside the dev home.
  An install folder under a folder every signed-in account may change (such as `C:\hide-dev`, which inherits that from `C:\`) fails the install folder's check, so keep the device home below the account's home, such as `~/.hide-dev/<run>/home`.
  It is a development variable only, read from the candidate Mac's environment, and a value it does not take fails the daemon's check.
- Reuse one SSH connection (`-o ControlMaster=auto -o ControlPath=<short path> -o ControlPersist=120`); dozens of fresh connections fail with "Too many authentication failures".
- A web-attached pane grows its row count, so read it with a large `--lines`.
- Run every remote cleanup after the local daemon and server stop, or in its own `try`; an ssh that threw inside `finally` once leaked a hided.
