# 0019. Agent profiles and accounts

- Status: Accepted
- Date: 2026-11-08
- Code: `hide-agent-adapter/src/account.rs`, `hide-host/src/account_sign_in.rs`, `hide-core/src/runtime/account_sign_in.rs`, `hide-core/src/agent_profiles.rs`, `hide-core/src/agent_profiles/`, `hide-node-link/src/profiles.rs`, `hide-host/src/profiles.rs`, `hide-core/src/launch.rs`, `hide-core/src/runtime/desk/profiles.rs`, `scripts/check-agent-folders.sh`

This guide is kept as pieces under [docs/adr/0019-agent-profiles-and-accounts/](0019-agent-profiles-and-accounts/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/adr/0019-agent-profiles-and-accounts.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md) | `hide-agent-adapter/src/account.rs`, `hide-agent-adapter/src/definition/file.rs`, `scripts/check-agent-folders.sh` |
| [An account made by signing in, and what it shares](0019-agent-profiles-and-accounts/sign-in-and-sharing.md) | `hide-host/src/account_sign_in.rs`, `hide-host/src/shared_setup.rs`, `hide-core/src/runtime/account_sign_in.rs`, `hide-node-link/src/account_sign_in.rs` |
| [A machine's profiles and their changes](0019-agent-profiles-and-accounts/profile-file.md) | `hide-host/src/profiles.rs`, `hide-node-link/src/profiles.rs`, `hide-core/src/agent_profiles.rs`, `hide-core/src/agent_profiles/`, `hide-core/src/runtime/agent_profiles.rs` |
| [Starts, a bot's seat and usage in an account](0019-agent-profiles-and-accounts/starts.md) | `hide-core/src/launch.rs`, `hide-core/src/runtime/desk/profiles.rs`, `hide-host/src/login.rs`, `hide-host/src/usage.rs` |

## Decision

Moved to [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md#decision).

### Agent profiles and accounts

Moved to [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md#agent-profiles-and-accounts).

#### `[account]` in a definition file

Moved to [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md#account-in-a-definition-file).

#### `resolve`

Moved to [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md#resolve).

#### Who does what

Moved to [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md#who-does-what).

#### An account made by its own sign-in

Moved to [An account made by signing in, and what it shares](0019-agent-profiles-and-accounts/sign-in-and-sharing.md#an-account-made-by-its-own-sign-in).

#### What an account shares with the default one

Moved to [An account made by signing in, and what it shares](0019-agent-profiles-and-accounts/sign-in-and-sharing.md#what-an-account-shares-with-the-default-one).

#### The node's profile file

Moved to [A machine's profiles and their changes](0019-agent-profiles-and-accounts/profile-file.md#the-nodes-profile-file).

#### A copy's own account

Moved to [What a definition says of an account](0019-agent-profiles-and-accounts/definitions.md#a-copys-own-account).

#### Changing a machine's profiles

Moved to [A machine's profiles and their changes](0019-agent-profiles-and-accounts/profile-file.md#changing-a-machines-profiles).

#### Starting an agent with a profile

Moved to [Starts, a bot's seat and usage in an account](0019-agent-profiles-and-accounts/starts.md#starting-an-agent-with-a-profile).

#### A bot's seat

Moved to [Starts, a bot's seat and usage in an account](0019-agent-profiles-and-accounts/starts.md#a-bots-seat).

#### A profile account's usage, sign-in and the account a hook reports

Moved to [Starts, a bot's seat and usage in an account](0019-agent-profiles-and-accounts/starts.md#a-profile-accounts-usage-sign-in-and-the-account-a-hook-reports).
