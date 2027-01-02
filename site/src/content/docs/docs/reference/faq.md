---
title: FAQ
description: Short answers to what people ask before and just after they install hide.
sidebar:
  order: 4
---

## Is hide a wrapper around my agent?

No. Your agent runs in a terminal pane as its own program, with its own sign-in.
hide does not bundle authentication: every agent CLI keeps its own sign-in state and credentials, and hide never starts a different agent in place of one you chose.

What hide does add is a small piece for each agent, so it can see what the agent does inside its own process, such as the subagents it starts:

- Hide's entries in the agent's own settings file, for example `~/.claude/settings.json` for Claude Code and `~/.codex/hooks.json` for Codex. Other agents get a hook file, plugin or extension of their own.
- A `hide` skill, plus `hide-mission` and `hide-issue`, that the agent can call.

hide appends one entry per event and touches nothing else in the file, so entries other tools put there stay.
On a computer where hide has never run, it holds off until you answer which agents to set up in the first-run wizard.
When you uninstall, these pieces stay and do nothing; the [install guide](https://github.com/with-hide/hide/blob/main/docs/INSTALL.md#uninstall) lists what to delete.

## Which agents work with it?

Claude Code, Codex, Grok, Pi, omp, Antigravity, Hermes and OpenCode, and [omo](#can-i-use-omo) from a file you add.
Install the agent's CLI and sign in to it first; hide starts it, it does not sign in for you.
Cursor is retired: you can still read its existing conversations, but hide does not start it.

Grok has three differences today:

- A letter to Grok is rung only while Grok is at rest; while it works, Grok takes due letters at its next tool call.
- Grok does not receive Project Memory cards, because its adapter has no route for them yet.
- Desk lists Grok dimmed and never starts it, because hide cannot hold Grok in a mode that asks before it acts.

Hermes has four things to know:

- hide starts `hermes chat`. Hermes's other screen, `hermes --tui`, loads no plugin, so hide cannot follow it.
- Hermes runs all your conversations in one background process. If it was already running when you turned Hermes on in hide, run `hermes gateway restart` once, so guidance, letters and guards begin.
- A first instruction that begins with `/` runs as a Hermes command.
- For a second account, give hide a folder inside `~/.hermes/profiles/`, such as `~/.hermes/profiles/work`. Any other folder makes Hermes install about 1 GB of its own again.

OpenCode has four things to know:

- hide works with OpenCode 2, from 2.1.0 on. If you have OpenCode 1, hide shows it as too old: run `opencode upgrade --major` first. Your older conversations come along.
- To start it with a model, type the model as OpenCode names it, with its provider first, such as `anthropic/claude-sonnet-5.6`. hide has no list of OpenCode's models.
- A first instruction that begins with `/` runs as an OpenCode command.
- To use two accounts at the same time, give the second one a port of its own: run `opencode service set port 49400` in that account. OpenCode's background server takes one port and says so when another has it.

## Can I use omo?

Yes. omo (the `omo` command) is built on Pi, and hide starts a program built on an agent it knows from one short file.
You do this once per computer, and you do not need Pi.

1. Run `omo` once in any terminal and sign in, so that it makes its own folder.
2. Save this whole file as `~/.hide/agents/omo.toml` (on Windows, `.hide\agents\omo.toml` in your user folder):

   ```toml
   schema = 1
   id = "omo"
   name = "omo"
   based_on = "pi"
   executables = ["omo"]
   home = "~/.omo/agent"

   # What omo's screen shows, so its questions reach Needs You.
   [screen]
   version = "1"
   min_engine_version = 1

   [[screen.rules]]
   id = "trust_folder"
   state = "blocked"
   asks = "folder_trust"
   priority = 300
   region = "bottom_non_empty_lines(24)"
   visible_blocker = true
   line_regex = ['^\s*Trust project folder\?\s*$', '^\s*(→\s*)?Do not trust\s*$']
   regex = ['enter select[^\n]*\n[─\s]*\z']

   [[screen.rules]]
   id = "asks_you"
   state = "blocked"
   priority = 200
   region = "bottom_non_empty_lines(24)"
   visible_blocker = true
   line_regex = ['^\s*Ask user( · .*)?$']
   regex = ['esc cancel\s*\n─+\n[^❯─]*\z']

   [[screen.rules]]
   id = "working"
   state = "working"
   priority = 100
   region = "bottom_non_empty_lines(12)"
   line_regex = ['^── . Working \(']
   ```

3. Open Settings > Agents. hide reads the file then, and **omo** is listed under **Added**.
4. Start an agent and pick **omo**, or type `omo` in a pane.

omo then starts with your prompt and model, takes hide's guidance and letters, sleeps, wakes and forks, and its conversations and usage show in hide. Pi, if you have it, keeps its own folder and sign-in.
An agent in a hide pane starts one with `hide agent spawn --kind omo`.
An omo that was already open when you saved the file has to be started again.
If you added omo as a Pi profile before, remove that profile: the file replaces it.

If omo is not listed, its row under **Added** says what to correct: a file hide could not read is there with the reason, and so is a program hide does not find on the computer.
To take omo out, choose **Remove** in the row's **⋯**, or delete the file.
For a connected device, put the same file in the device's own `~/.hide/agents` too.

What works differently from other agents:

- **You answer omo's questions in its pane.** The row shows under Needs You; the buttons on hide's own card and on the phone do not press omo's choices yet.
- **Past omo sessions and token usage are listed under Pi.** Resuming one starts omo.
- **Commands omo runs show as `eval` cards.** omo runs them from a script, so the conversation has the script and not one card per command. hide's protections still check each command.

A program built on Claude Code, Codex, Grok or Pi is added the same way with the first six lines alone: put its own names and program in them, the agent it is built on in `based_on` (`claude-code`, `codex`, `grok` or `pi`), and the folder it keeps its own files in in `home`.
Leave the `[screen]` part out: those lines read omo's screen, and without them hide reads the program's screen as it reads the agent it is built on.

This was checked with omo 5.1.193 and 5.1.194 on macOS. Windows and Linux use the same file and have not been tried yet.
The older omo, a plugin for OpenCode (`oh-my-opencode`), needs no file: hide runs OpenCode itself. How the two work together in hide has not been tried yet.

## Can I use Gajae-Code?

Yes, the same way as omo. Gajae-Code (the `gjc` command) is of Pi's family, and hide starts it from one short file.
You do this once per computer, and you do not need Pi.

1. Run `gjc` once in any terminal and sign in, so that it makes its own folder.
2. Save this whole file as `~/.hide/agents/gjc.toml` (on Windows, `.hide\agents\gjc.toml` in your user folder):

   ```toml
   schema = 1
   id = "gjc"
   name = "Gajae-Code"
   based_on = "pi"
   executables = ["gjc"]
   home = "~/.gjc/agent"

   # What Gajae-Code's screen shows, so its questions reach Needs You.
   [screen]
   version = "1"
   min_engine_version = 2

   [[screen.rules]]
   id = "first_run"
   state = "blocked"
   priority = 950
   region = "bottom_non_empty_lines(24)"
   visible_blocker = true
   all = [
     { line_regex = ['^\s*(Choose your interface language|Frictionless onboarding|간편 온보딩|簡単オンボーディング|轻松入门|Incorporación sencilla|Configuration rapide|Reibungsloser Einstieg)'] },
     { regex = ['\n\s*↑/↓ [^\n]*\n\s*─{4,}\s*\z'] },
   ]

   [[screen.rules]]
   id = "session_held"
   state = "blocked"
   priority = 950
   region = "bottom_non_empty_lines(24)"
   visible_blocker = true
   all = [
     { line_regex = ['^\s*This session is open in another'] },
     { regex = ['\n\s*─{4,}\s*\z'] },
   ]

   [[screen.rules]]
   id = "ask"
   state = "blocked"
   priority = 900
   region = "bottom_non_empty_lines(24)"
   visible_blocker = true
   regex = ['\n\s*↑/↓ select\s+enter\s+esc[^\n]*\n(\s*[^\n─]*\n){0,4}\s*─{4,}\s*\z']
   ```

3. Open Settings > Agents. hide reads the file then, and **Gajae-Code** is listed under **Added**.
4. Start an agent and pick **Gajae-Code**, or type `gjc` in a pane.

Gajae-Code then starts with your prompt and model, takes hide's guidance and letters, shows its conversation and its title in hide, and sleeps and wakes into the same conversation.
A Gajae-Code that was already open when you saved the file has to be started again.
To take it out, or if it is not listed, do as for omo above.

What hide does not do for Gajae-Code yet:

- **hide's protections do not fully hold in Gajae-Code.** hide checks the commands it runs in its shell and the files it reads, writes and edits with the tools Pi has too. Its own tools (`monitor`, `bisect`, `python`, `vim`, `eval` cells, `generate_image`) are not checked, and neither is a `read` with line numbers or with an `@` before the path.
- **Do not change the effort from hide while Gajae-Code runs.** hide types Pi's `/thinking` command, and Gajae-Code takes it as a prompt. Change it in Gajae-Code itself.
- **Start it with a model Gajae-Code knows.** With any other it opens its model list and drops the first prompt.
- **Leave `GJC_CODING_AGENT_DIR` unset in your shell.** Gajae-Code uses that folder in place of the one hide gives it, so with it set to another folder hide's guidance and letters do not arrive.
- **With a `gjc` folder under `$XDG_DATA_HOME`, hide does not find the conversation.** On macOS and Linux Gajae-Code can keep its sessions in `$XDG_DATA_HOME/gjc/sessions` when that folder is already there, in place of the folder hide reads. Then the conversation, its title and waking into the same conversation do not work. This is read from Gajae-Code's program and was not run.
- **You answer Gajae-Code's questions in its pane**, as with omo, and hide's conversation shows such a question as not answered even after you answered it. Its past sessions and token usage are listed under Pi.
- **In a pane narrower than about 30 columns a letter waits for your next prompt.** Gajae-Code cuts the hint in its empty prompt there, and hide cannot tell it from a draft.
- **While a question and its answer are still on the screen, a letter can also wait for your next prompt.**
- **Its subagents are not counted, and a session you move to another folder inside Gajae-Code is followed only after it is started again.**

This was checked with Gajae-Code 0.24.1 on macOS, with a stand-in model. Windows and Linux use the same file and have not been tried yet.

## How do I connect my phone?

1. On your computer, open Settings > Devices, choose **+ Add device**, then **Phone**.
2. The QR window shows the QR once the relay is connected. Every phone pairs with this one QR, and there is nothing to turn on first.
3. On an iPhone, install [Hide from the App Store](https://apps.apple.com/app/hide-remote-coding-agents/id6832780181), and on an Android phone [Hide from Google Play](https://play.google.com/store/apps/details?id=me.grab.hide.android); then choose **Scan QR code**. On any other phone, scan the code with the camera; it opens `app.withhide.dev`; tap **Connect**.
4. In a browser, you can keep it as an app with Share, then Add to Home Screen.

You need no Hide account, payment or Tailscale installation.
The code works for five minutes, and one phone uses it once.
Keep your computer awake and connected: when it sleeps or goes offline the phone says it cannot connect and retries when the computer returns.
Each computer allows four paired phones; Settings > Devices lists them under **Phones**, and each phone's **⋯** renames or disconnects it.
On Android, notifications also need a computer running a Hide release that sends them to the Android app; an older Hide tells the app that the computer is older, and the rest of the app still works.
To get notifications, allow them in the phone app, then choose when the computer pushes them in Settings > Notifications: `Off`, `Only when the app is closed` or `Always`.
The phone is told only when an agent needs your answer, a question, an approval or a block, and an agent that settles on its question within a few seconds is one notification.
If your computer and phone are on the same Tailscale network, the iOS and Android apps go straight to the computer over Tailscale and fall back to the relay on their own; nothing needs setting up, and the conversation stays encrypted the same way. A phone paired through the older Tailscale address asks you to scan the QR again.
If the connection does not work, see [Troubleshooting](/docs/reference/troubleshooting/).

## Can the relay read my conversations?

No. Your phone and your computer encrypt the messages before they leave either one, and the relay only passes them along.
It cannot read your conversations, commands or phone credentials.
It can see routing identifiers, when connections happen and how much data passes through, and it does not keep messages for later delivery.
Your agents, the core and Hide AI still run on your own machines, using the CLIs you signed in to; those CLIs talk to their providers as they do without hide.

## What does hide send over the internet?

- Your phone's messages, through the encrypted relay described above, only when Mobile is on.
- Usage counts, only while Settings > Privacy > **Share usage statistics** is on, which it is by default. It collects counts of connections, agent and mission starts, device and phone connections and practice chapters, with the app version and operating system. It does not send conversations or code. Turn the switch off and no new counts are collected.
- A look at hide's GitHub releases for updates ([Does hide update itself?](#does-hide-update-itself)).

## Which systems does hide run on?

Apple Silicon Macs with macOS 14 or later, Windows x64 and Linux x64 (`.deb` and `.rpm` packages).
An Intel Mac and a Windows ARM PC are not supported.
On Windows 11, turn Smart App Control off first: it blocks programs that are not signed, and hide is not signed yet ([how to turn it off](/docs/reference/troubleshooting/#smart-app-control-blocks-hide-on-windows-11)).
You can also use a Mac, Windows PC or Linux machine as a device: connect it from Settings > Devices over SSH.

## Why do Windows and Linux warn me when I install?

The macOS app is signed and notarized.
The Windows installer and the Linux packages are not signed, so Windows SmartScreen warns about the installer, and apt and dnf install a local file you checked yourself.
Every download has a `.sha256` file beside it: check it before you install.
The steps for each system are in the [install guide](https://github.com/with-hide/hide/blob/main/docs/INSTALL.md#install-a-release), and the SmartScreen steps are in [Troubleshooting](/docs/reference/troubleshooting/#windows-says-windows-protected-your-pc).

## Does hide update itself?

Yes. A packaged release looks for a new release shortly after it opens, every two hours after that, and when you return to the app after an hour or more away.
It downloads in the background and shows nothing until the update is ready: a dot appears on the `?` button in the sidebar.
Choose **Restart** in the Help menu, or **Restart now** in Settings > About, to install it.
macOS and Windows also install it the next time you quit; Linux installs it only when you choose Restart.
A download whose digest does not match the release's update file is discarded.
Your state in `~/.hide` and your panes and agents keep running through an update.
When a release fixes a problem in your version, its card says **Required update** and stays open, with no **Later**, until you restart; hide never restarts by itself, and your agents and panes keep running when you do.

## Does hide keep running after I close the window?

The window is the app; the daemon, `hided`, keeps your panes and agents running.
On macOS the app stays open with no window until you quit it; on Windows and Linux, closing the last window quits the app.
Either way `hided` keeps running while a pane runs.
With no pane running and no window connected, it exits after ten minutes.

## Where does hide keep my files?

Everything hide owns on a computer is under `~/.hide`, and every folder it makes there is private to your account.
Quitting hide and moving it to the Trash removes the app and keeps `~/.hide` and the app's profile; delete both only when you want to reset hide's saved state.

## What are the keyboard shortcuts?

The full list, for macOS, Windows and Linux, is on [Keyboard shortcuts](/docs/reference/shortcuts/).
In the app, open it with `⌘/` on macOS or `Ctrl+Shift+/` on Windows and Linux.
