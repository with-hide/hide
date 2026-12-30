# An account made by signing in, and what it shares

- Code: `hide-host/src/account_sign_in.rs`, `hide-host/src/shared_setup.rs`, `hide-core/src/runtime/account_sign_in.rs`, `hide-node-link/src/account_sign_in.rs`
- Index: [0019-agent-profiles-and-accounts.md](../0019-agent-profiles-and-accounts.md)

## An account made by its own sign-in

A definition's `[account.sign_in]` says how the agent signs a new account in without its own screen: `run`, its arguments that open the page and wait; `without`, the variables of the operator's terminal it runs without, since they would keep the sign-in elsewhere (Claude Code's `CLAUDE_SECURESTORAGE_CONFIG_DIR` names the keychain item, so a new sign-in would replace the one in use); `browser_variable`, for an agent that hands its page to the program `BROWSER` names; and `who`, where the account's login file says whose it is (`id`, the values that together tell two accounts apart, and `name`, the email the operator knows it by, read under `/claims` when they stand in a signed token).
Claude Code, Codex, Grok and agy have one; another agent gets one once its own sign-in was measured.
`run` is left out for an agent whose page never comes back to it (Grok's device code, agy's code to paste): `elsewhere` is its way on every machine, and no browser opens before the window's press.

`elsewhere` is the same for an operator who sits at another machine: its own `run`, and `pasted_code_has`, what stands inside a whole code of a page that gives one (Claude Code's `#`, agy's `/`, which the address of its last page has too); without it the agent prints the code its page asks for (Codex's `--device-auth`).

The node runs it (`Call::AccountSignIn`, protocol 117, `hide-host/src/account_sign_in.rs`) in a new private folder under `~/.hide/accounts/<agent>` (`hide_kit::layout::accounts`), one at a time, for at most ten minutes, reporting at least once a second; a report answered with false, or the node's end, ends the agent's whole process tree.
An agent with `run` opens the browser itself. On macOS and Linux a script of the folder stands in `BROWSER`, which keeps the address for the window to copy and then opens it: the address Claude Code prints is another one, which wants a code pasted back.
Two sign-ins are one account when every `id` is the same: Claude Code's person and organization, since a limit is one organization's, Codex's team and email, since a team's id is every member's, and Grok's person and team, read in the first scope of its file that names a person (`/*/`), and agy's email. An account with no team or organization is known by its person alone.
agy's default account keeps its sign-in in the keychain, which Hide does not read, so the same Google account signed in again is not known for it.

The folder carries a mark until a profile names it, and only a marked folder that no profile names, by whatever spelling, is ever removed, with Claude Code's keychain item for that folder first (`login::forget`).
The agent's own sign-out is never run: it ends the sign-in at the provider too, and nobody measured whether that ends another sign-in of the same account, such as the one the operator works in.
A folder is removed on every end but a new account's, on `Call::AccountSignInDiscard`, and, for a folder a stopped node left an hour ago or more, at the next sign-in.
The core keeps the one sign-in in the `account_sign_in` slot and gives the account its name through the ordinary add (`ProfileApply`), and gives up no account whose add is on its way (`AddedAccount`): a refused add of a closed dialog does. So an account made this way is a profile like any other; deleting it leaves its folder and its sign-in, as deleting any profile does.
No address, email or folder of a sign-in is logged.

The page the agent opens answers to `localhost` of the machine that signs in, so for an operator at another machine (a connected device, or the core's own from a window elsewhere, `away`) the node runs `elsewhere` (protocol 118): `BROWSER` opens nothing, the page is the printed one, and the window opens it.
A pasted code goes to the agent's input through `Call::AccountSignInCode`, which the node hands to the one sign-in that runs. The core sends only a whole one, since a wrong one ends the sign-in and Claude Code answers a short one with a line of its own words alone.
A device whose node does not answer is refused before anything runs (`machine_unavailable`).

## An account signed in on the agent's own screen

Pi, omp, Hermes and OpenCode sign in to one of many providers, picked on their own screen, so Hide runs no sign-in of theirs.
A definition's `[account.new]` says how a new account begins instead: Hide makes its place, and the agent opened there signs it in.
The place is the node's to make (`ProfileOp::Add::new_account`, protocol 121, `new_place` in `hide-host/src/profiles.rs`): a name for omp, else a folder below `below`, the agent's own folder of accounts, or below Hide's.
Hermes has one (`{HERMES_HOME}/profiles`), since it puts its packages into any other folder first, for minutes.
It is called as the profile is where that can name a folder nothing is in yet, else by the profile's id.
`port` is the setting that gives OpenCode's background server a port: two accounts with none share one, and the second does not start (2.6.7, measured 2026-12-30). The node writes one that nothing listens on and no other profile has.
`types` is what the operator types there where the agent does not ask by itself: `/connect` for OpenCode, `/login` for Pi.
The profile is added first, so an account nobody signed in is a row that says `로그인 필요` where Hide can tell, and opens again.

## What an account shares with the default one

An account made for a second sign-in starts empty, so an agent that goes on in it would lose the operator's own rules and skills.
A definition's `[account.shared]` names what may be shared, in the account's own folder (`state`): `whole`, files and folders shared as they are (Claude Code's `CLAUDE.md`, `commands` and `agents`; Codex's `AGENTS.md`, `agents` and `prompts`), and `each`, folders whose entries are shared one by one because the agent or Hide keeps some of its own there (`skills`).
A settings file is never one: it holds Hide's hooks and the account's own choices.
Skills and MCP servers kept in Hide reach every account by themselves ([ADR 0057](../0057-install-kit.md#the-store-of-skills-and-mcp-items)), so this is for what the operator put in the default folder by hand.

Sharing is a link, not a copy, so neither side goes stale (`hide-host/src/shared_setup.rs`, protocol 119).
The profile file keeps `shares` with each profile, off for one that does not say; the node links at the add, at a change of it (`ProfileOp::Share`) and before each start, so what was added to the default account since is there.
An account shares while one of the profiles that run in it does.
A link is made only at a name the account has nothing at, and only a link into the default account's folder is taken out: when the original is gone, when the account stops sharing, and when the profile is removed.
The file marks a profile whose account may hold such links (`linked`) before the first is made and until the last is out, so what a failure or the node's end left is taken out at the next change or start, and a profile being removed is not forgotten before; an account without the mark is never touched, so a link the operator made in it by hand stays.
Every link is made and taken out while the file is held, and only in an account whose folders pass the kit's judgment of a profile account (`hide_kit::account_writable`).
The skills the kit writes in every account, or once wrote, are never linked: it judges them as one piece, which a link among them stops.
In an account so marked the store reads a link into the default account's skills as that account's skill (`Place::shares`): it is listed once, stays while the skill is the operator's, and makes way for Hide's own copy once the store keeps the skill.
A link that cannot be made, such as one to a file on a Windows account that may not make one, is logged and left out, and the start goes on.
