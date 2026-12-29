# Browser displays

A web page in hide is a display in a View area, beside the files and diffs of the same Workspace (issue 155).
It is a tab like any other view: it splits, moves, closes, and comes back after a relaunch with the rest of the layout.
The page itself is drawn by the desktop app, a native Chromium view laid over the area's slot; a plain browser tab that serves the shell cannot draw one and says so.
There is no Herdr browser pane and no chromux profile behind it, and nothing is screencast.

This guide is kept as pieces under [docs/browser-displays/](browser-displays/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/BROWSER_DISPLAYS.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Ownership, opening a page and Workspace servers](browser-displays/ownership-and-opening.md) | `hide-core/src/view_layout.rs`, `hide-core/src/runtime/view_areas.rs`, `hided/src/browser_control.rs`, `hided/src/cli.rs`, `hided/src/browser_routes.rs`, `desktop/src/main/browser.ts` |
| [Scoped browser control, agent page commands and comment mode](browser-displays/agent-control.md) | `hided/src/browser_control.rs`, `hided/src/browser_page/`, `hided/src/server.rs`, `hided/assets/browser/comment.js`, `hide-agent-hooks/src/workspace_context.rs`, `desktop/src/main/browserCdp.ts`, `web/src/ViewComments.tsx` |
| [File pages and the file address boundary](browser-displays/file-boundary.md) | `desktop/src/main/browser.ts`, `desktop/src/main/browserSync.ts`, `desktop/src/main/externalFiles.ts`, `hided/src/outside_open.rs`, `hided/src/outside_files.rs`, `contracts/outside-judgement.json`, `contracts/outside-kinds.json`, `desktop/scripts/fuses.mjs`, `hided/src/page_forward.rs`, `hided/src/node_pages.rs`, `hided/src/node_browser.rs` |
| [Pages on a paired machine's screen](browser-displays/other-computer.md) | `desktop/src/channel.ts`, `desktop/src/main/browserSync.ts`, `desktop/src/main/remoteEgress.ts`, `web/src/host.ts`, `web/src/ExternalDisplay.tsx`, `hided/src/browser_routes.rs`, `hided/src/browser_relay.rs`, `contracts/outside-reads.json` |
| [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md) | `desktop/src/main/browserSync.ts`, `desktop/src/main/pageIdentity.ts`, `desktop/src/main/pageKeys.ts`, `web/src/browserViews.ts`, `web/src/browserDevice.ts`, `web/src/shellDrag.ts`, `web/src/tooltipSide.ts`, `web/src/loopbackHost.ts`, `desktop/src/main/externalLink.ts` |
| [Browser display verification](browser-displays/verification.md) | `desktop/e2e/browser.spec.ts`, `desktop/src/main/pageIdentity.test.ts`, `desktop/e2e/device-lan.spec.ts`, `desktop/e2e/remote-browser-agent.spec.ts`, `desktop/src/main/browser.test.ts`, `desktop/src/main/browserSync.test.ts`, `desktop/src/main/browserCdp.test.ts`, `web/src/browserViews.test.ts` |

## Who owns what

Moved to [Ownership, opening a page and Workspace servers](browser-displays/ownership-and-opening.md#who-owns-what).

## Opening a page

Moved to [Ownership, opening a page and Workspace servers](browser-displays/ownership-and-opening.md#opening-a-page).

## Scoped browser control

Moved to [Scoped browser control, agent page commands and comment mode](browser-displays/agent-control.md#scoped-browser-control).

### Client invocations

Moved to [Scoped browser control, agent page commands and comment mode](browser-displays/agent-control.md#client-invocations).

## Agent page commands

Moved to [Scoped browser control, agent page commands and comment mode](browser-displays/agent-control.md#agent-page-commands).

## Comment mode

Moved to [Scoped browser control, agent page commands and comment mode](browser-displays/agent-control.md#comment-mode).

## The file boundary

Moved to [File pages and the file address boundary](browser-displays/file-boundary.md#the-file-boundary).

### Outside pages

Moved to [File pages and the file address boundary](browser-displays/file-boundary.md#outside-pages).

### A screen whose core runs on another machine

Moved to [File pages and the file address boundary](browser-displays/file-boundary.md#a-screen-whose-core-runs-on-another-machine).

## A page in another computer's screen

Moved to [Pages on a paired machine's screen](browser-displays/other-computer.md#a-page-in-another-computers-screen).

## The page and its limits

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#the-page-and-its-limits).

### Unloading hidden pages

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#unloading-hidden-pages).

## Keyboard ownership and cycling

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#keyboard-ownership-and-cycling).

## Popups

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#popups).

## Zoom

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#zoom).

## Device size

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#device-size).

## Overlays

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#overlays).

## States

Moved to [The page, its keyboard, popups, size, overlays and states](browser-displays/page-behavior.md#states).

## Verification

Moved to [Browser display verification](browser-displays/verification.md#verification).

## Running Workspace servers

Moved to [Ownership, opening a page and Workspace servers](browser-displays/ownership-and-opening.md#running-workspace-servers).
