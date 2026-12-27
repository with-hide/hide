# 0059. The mobile companion

- Status: Accepted
- Date: 2026-09-28
- Code: `hided/src/mobile/`, `web/src/mobile/`, `hide-relay-protocol/`

This guide is kept as pieces under [docs/adr/0059-mobile-companion/](0059-mobile-companion/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/adr/0059-mobile-companion.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Transport, the phone app and pairing](0059-mobile-companion/transport-and-app.md) | `hided/src/mobile/relay.rs`, `hided/src/mobile/direct.rs`, `hided/src/mobile/tailscale.rs`, `hided/src/mobile/phones.rs`, `hide-relay-protocol/`, `web/src/mobile/loader.tsx`, `web/src/mobile/hosts.ts`, `web/src/mobile/relaySocket.ts` |
| [Files, questions and input from the phone](0059-mobile-companion/files-and-input.md) | `hided/src/mobile/looks.rs`, `hided/src/mobile/look_budget.rs`, `hided/src/mobile/public_page.rs`, `hided/src/mobile/html_look.rs`, `hided/src/mobile/ask.rs`, `hided/src/mobile/pane.rs`, `web/src/mobile/` |
| [What the phone keeps](0059-mobile-companion/kept-on-the-phone.md) | `web/src/mobile/keptStore.ts`, `web/src/mobile/keptTalk.ts`, `web/src/mobile/keptList.ts`, `web/src/mobile/keptBoxes.ts` |
| [Missions, pull requests, automations and push](0059-mobile-companion/frames-and-push.md) | `hided/src/mobile/prs.rs`, `hided/src/mobile/bots.rs`, `hided/src/mobile/push.rs`, `hided/src/mobile/mod.rs`, `web/src/mobile/appPush.ts` |

## Decision

Moved to [Transport, the phone app and pairing](0059-mobile-companion/transport-and-app.md#decision).

### The mobile companion

Moved to [Transport, the phone app and pairing](0059-mobile-companion/transport-and-app.md#the-mobile-companion).

#### The phone app

Moved to [Transport, the phone app and pairing](0059-mobile-companion/transport-and-app.md#the-phone-app).

#### Pairing and the phone's vocabulary

Moved to [Transport, the phone app and pairing](0059-mobile-companion/transport-and-app.md#pairing-and-the-phones-vocabulary).

#### Files on the phone

Moved to [Files, questions and input from the phone](0059-mobile-companion/files-and-input.md#files-on-the-phone).

#### What the phone keeps

Moved to [What the phone keeps](0059-mobile-companion/kept-on-the-phone.md#what-the-phone-keeps).

#### Questions, terminal rows and input

Moved to [Files, questions and input from the phone](0059-mobile-companion/files-and-input.md#questions-terminal-rows-and-input).

#### Missions, pull requests and automations

Moved to [Missions, pull requests, automations and push](0059-mobile-companion/frames-and-push.md#missions-pull-requests-and-automations).

#### Push and desktop notices

The notice payload and standing-tag reconciliation live in [Missions, pull requests, automations and push](0059-mobile-companion/frames-and-push.md#push-and-desktop-notices).
