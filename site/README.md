# hide site: the introduction page and the user docs

This directory is one Astro project for `withhide.dev`: the introduction page, prepared for issue #338, and the user docs at `/docs`.
The page itself has no framework, webfont service, cookies, or application environment variables: it is plain HTML, CSS and scripts in `public/`, which the build copies to the site's root unchanged, so `index.html` is served at `/` byte for byte and every relative path in it (`./assets/...`) still resolves.
The docs are Starlight (`src/content/docs/docs/`), which serves `/docs/*`; no build step touches the landing.
Vercel Web Analytics records visitors and page views through the deferred `/_vercel/insights/script.js` script in `index.html`, using Vercel's plain-HTML integration without an npm package.
Web Analytics must be enabled for the hosting project and the site redeployed before Vercel serves the insights routes; no API key belongs in the page.
Local static previews do not serve these Vercel routes, so an analytics-script 404 there is expected and does not prevent the site from working.
After deployment, verify a successful insights script load and page-view POST in the browser's Network panel, then confirm the visit in the project's Analytics dashboard.
Bricolage Grotesque (headings and body) and Geist Mono (the labels of the download, privacy and support pages and the docs' code) are served from `assets/fonts/` under the SIL Open Font License (`OFL-BricolageGrotesque.txt`, `OFL-Geist.txt`), copied unchanged from the `@fontsource-variable/bricolage-grotesque` 5.3.0 and `geist` 1.4.2 npm packages.
Building or serving the site locally does not publish it or configure the domain.
`llms.txt` lists the guides an agent reads to use or build hide, as links to their Markdown on the main branch; it names guides, never a release or a figure, so it changes only when a guide is added, renamed or retired.

## Layout

| Path | What it is |
| --- | --- |
| `public/` | The introduction page (`index.html`, `landing.css`, `landing.js`), the download, privacy and support pages (`download.html`, `privacy.html`, `support.html`, all three on `styles.css`), and `downloads.js`, `platform-marks.js`, `llms.txt`, `cli`, `cli.ps1`, `vercel.json` and `assets/`. Every other path in this README that names `index.html` or `assets/` means this folder. |
| `src/content/docs/docs/{start,guides,features,reference}/` | The docs, in the four sidebar groups. The folder carries the `docs/` prefix, so a page's address is its path under it. |
| `src/data/cli-notes.json` | One human line and an example per `hide` command, which the generated CLI page needs. |
| `src/components/`, `src/styles/owl-field.css` | The header, the "Used in guides" list and the theme: the Owl Field variables of `public/styles.css` mapped onto Starlight's, in dark and light, with the site's two fonts from `public/assets/fonts/`. |
| `scripts/add-embed.mjs` | Copies the live parts to `dist/embed/` after the site builds. |

The pictures in the docs are the product's own components: `web/docs-embed.html?part=<id>`, built by `web/docs-embed.config.ts`, framed at `/embed/docs-embed.html?part=<id>&theme=dark|light&lang=en`; a small script in the page head keeps each frame on the page's theme.
A guide whose story spans a whole screen over several moments, which no single part draws, shows still captures of a gallery scene instead: `public/assets/docs/<guide>/` holds them as WebP at 2x, dark, cropped to what the step talks about, and `public/assets/docs/hide-bot/` is the gallery's `bot-guide` scene (`web/src/gallery/BotGuideScene.tsx`, `/gallery?scene=bot-guide&state=<state>&theme=dark&lang=en`), so a change to the room, a card or the box is captured again from it.
A guide names the features it uses in a `features: [id, ...]` header, and a feature page's "Used in guides" list is generated from those headers, never typed.
`site/` is a pnpm root of its own (`pnpm-workspace.yaml`, `pnpm-lock.yaml`), not a member of the repository's web, desktop and mobile workspace, so Astro is installed by no other lane and their frozen installs do not change.

## Build and checks

From the repository root:

```sh
bash scripts/verify-web.sh install docs          # the web shell's packages and the site's own
node scripts/docs/check-all.mjs --hide target/debug/hide
```

The site is pinned to pnpm 10.34.9 (`packageManager` in `package.json`, and the docs lane's `pnpm/action-setup`): run pnpm from inside `site/` (`cd site && pnpm install --frozen-lockfile`) so it switches to that version; a machine whose default is pnpm 12 fails with `ERR_PNPM_BAD_PM_VERSION` when it is pointed at `site/` from outside with `--dir`.

`check-all` is the docs lane's command (`docs/TESTING.md`, The user docs): it checks that guides and features name each other, generates the CLI reference from the help of one `hide` binary (the topics its `hide --help` lists, then each topic's `hide <topic> --help`) and `contracts/hide-cli.json` (failing on a command with no note, and on a note for a gone command), builds the live parts and builds the site into `site/dist/`.
`--hide <path>` (or `HIDE_BIN`) names the one `hide` whose topics' help owns which commands exist; the default is `target/debug/hide`, a build of this checkout (`bash scripts/verify-cargo.sh build -p hided --bin hide`). An installed app's `hide`, such as `/Applications/hide.app/Contents/Resources/hide`, is accepted but may be older than this commit, so `check-all` says so: a local pass with it is a limited check, and CI, which builds `hide` from the commit and passes it with `--ci`, is the gate.
`--checks-only` runs the checks before the builds (the guides, the site's tests and the generated pages) for a quick loop.
For writing pages with a reload, run `check-all` once (it writes the generated files and builds the live parts), then `cd site && pnpm dev`; the live frames load only from the built site, so check them with the preview below.
The download-policy tests and the checks on the privacy and support pages need no install, and the docs lane runs them inside `check-all`:

```sh
bash scripts/verify-web.sh site test
```

`privacy.html` and `support.html` are the two pages the App Store listing points at
as its privacy policy URL and support URL. Each carries an English and a Korean body
in one file, linked from the footer and from each other's header, and each states
only what the shipped code does: [`public/privacy.html`](public/privacy.html) is the authority for
what the desktop app, this site, the relay, the phone app and Hide AI send, and a
change to any of those changes this page in the same release.

Use Node.js 22.23.4 or later, the oldest Astro 7 builds on; the tests alone need 22.7, which recognizes the browser ES module in `public/downloads.js` without a package manifest of its own.
To preview the built site, run `cd site && pnpm preview --host 127.0.0.1 --port 4399` and open `http://127.0.0.1:4399/` and `/docs/`.
Browser modules require HTTP; opening `index.html` through `file:` is not the preview procedure.
Check desktop at 1440 pixels and mobile at 390 pixels, the download page and the docs in dark and light (the landing has one look), including keyboard navigation, text wrapping, each system leading the download section, a phone's hero, loading, unavailable and retry states on the landing and `/download`, and search and the theme switch in the docs.
Run evidence belongs under ignored `agents/runs/`, never in this directory or a commit.

## Deploying

Vercel is not linked to GitHub; the operator alone says when production changes, and it is deployed by hand from a scratch copy of the build, never from this checkout.
`vercel.json` ships inside the build, because it is in `public/`.

1. Build from the commit to publish: the two commands under Build and checks. The result is `site/dist/`.
2. Copy it to a scratch folder outside the repository: `scratch=$(mktemp -d) && cp -R site/dist/. "$scratch"`.
3. In the scratch folder, link it to the `withhide` project under team `yansfils-projects` (`vercel link --yes --project withhide --scope yansfils-projects`).
4. A preview is `vercel deploy`, which gives a unique URL and moves no domain; production is `vercel deploy --prod`, run only when the operator says.
5. Delete the `.vercel/` and `.env.local` the link wrote, and the scratch folder.
6. Open `/`, `/docs/`, `/docs/reference/cli/`, `/embed/docs-embed.html?part=task-row`, `/cli` and `/cli.ps1` on the deployment.

When shipping a release whose connect sentence points at `/cli` and `/cli.ps1`, publish the GitHub release first, then deploy the site so `/cli` and `/cli.ps1` serve a release that carries the bot relay road, and never ship a release whose connect sentence lands on a 404 on `withhide.dev`.

Vercel's own build does not run: the project has no framework preset and serves the files as uploaded.
Web Analytics records the landing as before; the docs pages load no analytics script.


## Download policy

The browser reads the unauthenticated GitHub `releases/latest` API for `with-hide/hide`.
It requests no credentials, permits one request at a time, and cancels a request after ten seconds or when leaving the page.
There is no polling or persistent release cache.
Only a release with explicit `draft: false`, `prerelease: false`, a stable `v<major>.<minor>.<patch>` tag and that tag's exact repository release URL is eligible.
All four installers below and their individual `.sha256` sidecars must exist exactly once, be uploaded, have a positive integer size, and have exact repository download URLs for the same release tag.

| Setup | Required installers |
| --- | --- |
| macOS, Apple Silicon | `hide-v<version>-macos-arm64.dmg` |
| Windows, x64 | `hide-v<version>-windows-x64-setup.exe` |
| Linux, x64 | `hide-v<version>-linux-x64.deb` and `hide-v<version>-linux-x64.rpm` |

Any incomplete pair withholds downloads for every platform.
Linux shows both packages, the `.deb` first, each with its own checksum.
The app updates itself from the release's update files afterwards, so the page offers only the installers ([INSTALL.md](../docs/INSTALL.md)).
The download section and `/download` (`public/download.html`) draw the same cards from one model (`platformCards`): a Desktop row with macOS, Windows and Linux and a Phone row with iPhone and Android, the Phone row first on a phone; the home page leaves the Linux commands out.
Each card carries its platform's mark (`public/platform-marks.js`: Apple, Linux and Android from Simple Icons 15.0.0, CC0, and Windows as four panes drawn there, since Simple Icons no longer carries it), all in the text colour, the requirement, its button, one line on what opening it shows (macOS opens with no warning and is dragged into Applications, Windows SmartScreen asks for More info and Run anyway, Linux names `apt` and `dnf` and, once the release is read, the exact commands), the checksum as an optional check and its guide under `/docs/`.
Each computer system has one supported processor, so the page never asks for one; the browser's OS suggestion only marks the visitor's card `Your system` and gives it the page's one primary button.
When Chromium's architecture hint names a processor the one build excludes (x86 on macOS, ARM on Windows), that card says so in one line instead; other browsers give no hint, so the requirement names the processor.
The cards never wait on GitHub: while the API loads, after any failure (a spent rate limit included) and for an incomplete release, each computer card's button opens the latest release on GitHub (`/releases/latest`), because the installers' names carry the version and so no stable direct link exists; the status line above the cards says why and offers to check again, and a validated release only refines the cards with its version, files and checksums.
The iPhone card links the App Store and the Android card Google Play, each with the lowest system its app runs on (`PHONES`); every page that links the App Store links the Google Play listing beside it (`tests/legal.test.mjs`).
The hero's button is the one shortcut past the download section (`heroOffer`): for a macOS or Windows suggestion it links that validated installer, and the line under it carries the requirement, the version with its release notes and what opening the file shows. The row under that line always leads to every system: the computers to the download section, each phone to its store.
It stands back to `Get hide ↓` for Linux, for no suggestion, before validation, after any failure, and when the architecture hint excludes the installer.
On a phone (`phoneOf`: an iPhone, or an Android phone) the hero leads with that phone's app in its store and offers `Get hide for your computer` second.
After the files the section links what to do next on this site: the practice screen, the first ten minutes and connecting a phone.
The installer, checksum and version-specific release links appear only after validation.
The site links the published checksum for the visitor to verify; it does not download and cryptographically verify the installer itself.
API errors, timeouts, invalid JSON, no public release and ineligible releases leave useful GitHub Releases and source-install links available.
The same links remain usable without JavaScript.
Browser QA should simulate GitHub responses at that external boundary for ready, incomplete, draft, loading, rate-limit and network-error cases, without changing the shipped source or following test download URLs.

## Content and artwork authority

The brand line, approved owl mark, palette and voice come from [BRAND.md](../docs/BRAND.md).
`assets/hide-mark.png` is an unchanged copy of `design/brand/hide-mark.png`; keep its full square and proportions.
`assets/hide-icon-blinking.svg` is an unchanged copy of `design/brand/hide-icon-blinking.svg`, the animated app icon, and `assets/hide-icon.svg` is the same file with its `<animateTransform>` elements removed, which leaves the resting pose.

The landing is the agent IDE for humans, told in one carved tree in morning light: many animals work in its hollows, and the owl at the top drinks its coffee.
It keeps one claim and one picture per section, in this order: the hero and a film of one job from a bot to a merge; the agents it runs; one agent that runs the rest; every machine; a mission; the terminal and the bot; the whole computer, at the desk and from the phone; what keeps the work going (memory, switching, updates); Hide AI; pricing and questions; the same tree at rest, with every download.
Each section's claims follow the owning guide: the supported agents [agent-hooks.md](../docs/agent-hooks.md), what a person is asked [status-model.md](../docs/status-model.md), agents writing to each other and a parent watching its children [delivery.md](../docs/delivery.md), machines and the phone [ARCHITECTURE.md](../docs/ARCHITECTURE.md) and [INSTALL.md](../docs/INSTALL.md), Hide AI and Project Memory [AI_PROVIDERS.md](../docs/AI_PROVIDERS.md), and the screens [UI_BEHAVIOR.md](../docs/UI_BEHAVIOR.md).
The page says only what the latest release does; the one thing it names ahead of a release, an agent in a pane going on in another account, says "Next release" and loses those words when it ships.
The agent list is plain `<li>` names because `scripts/tests/test_agent_journey_contract.py` reads it, so each mark is the item's `::before` in `landing.css`.

Every hide screen on the page is the app itself, never a drawing of it, over invented example work.
`assets/landing/mission-ui.mp4` is filmed from the gallery (`web/src/gallery/`), its state stepped frame by frame in a headless browser: a thirteen-step mission with a reviewer and a verifier beside each step.
`hero.mp4` (36 seconds) and `hero-tall.mp4`, the same film laid out upright for a phone, join such recordings over the carved scenes, all one invented job.
The first half is one window from end to end: a bot's room, where it opens a picture, a PDF and the page it builds; a terminal that starts an eighteen-step mission beside itself and hands out the steps; one question in the sidebar's Needs You; and four of the agents in their terminals.
Then come the windows of four computers and the mission's page on a phone.
Only the joins, the words on the ivory plates, the light that runs from the terminal to a step, the envelopes and the check marks are the film's own.
Inside a scene the picture stands still and the work moves; one scene gives way to the next by one slow move, never by a zoom (operator decision, 2026-12-30).
`team`, `memory` and `bot-*.webp` are stills of the same gallery at 2x.
So are `ask`, `using` and `phone.webp`, Hide & Peek's small window, the line the computer shows while Hide uses its screen, and the same conversation on a phone; the spreadsheet behind them is the only drawn window on the page, because it stands for the person's own app.
That section promises what [Ask with a hotkey](../docs/ui-behavior/ask-hotkey.md) does: a conversation begun over an app with the shortcut, carried on from the phone, with a step that sends, pays or deletes asked about there.
It does not say that a new conversation begun on the phone works in apps the same way, because an agent told nothing about `hide app` may reach an app by another road, where that question is not asked.
`mission-ui.webp`, `hero.webp` and `hero-tall.webp` are frames of the films, which stand until a film plays and stay under reduced motion.
A change to a screen the page shows is filmed again; maintainer capture tooling is maintained separately from this public repository.
The purple and red labels over the mission film are the page's (`.note`), placed on empty parts of the map and sized by the frame, with the seconds they show in their `data-from` and `data-to`.

`assets/landing/tree`, `tree-rest`, `crew`, `machines`, `scene-*`, `bough` and `letter` are the carved scenes, where the lime eyes are the owl's alone, generated with the approved mark as the reference for the owl, enlarged, and colour matched so that their sky is the page's `--sky`; the three widths of a wide scene are for `srcset`.
What moves in them is drawn by the page (`landing.js`) from what `index.html` already says at rest: the seven seats and the plaque of the orchestrator, the letters between the machines, the wheel on the bough.
Lime is what is done or pressed, and lantern orange is a person's turn and nothing else.
One rule runs every moving scene: it moves while it is on screen in a visible tab, the button on each film pauses all of them (what follows the scroll keeps following it), and under `prefers-reduced-motion` nothing moves by itself, while a press still shows its step.
Without script the page shows each scene at rest and links the latest release.

Supported agents are shown with their own marks, copied unchanged from the app's bundle (`assets/agents/`), whose sources and terms `web/src/assets/agents/manifest.json` records.
Antigravity's mark is among them on the operator's word (2026-12-30), although Google's brand terms ask for a request before a Google logo is used; taking it off the page is removing `antigravity.svg` from `landing.css`, `landing.js` and `index.html`.
The films show the marks the app itself draws.
The Discord mark in the header is Discord's own logo from Simple Icons (CC0), drawn inline in the text colour, as Discord's brand terms allow for linking to a server.

`assets/shots/` and the three `assets/video/kick-*.gif` belong to the repository's [README](../README.md): captures of the gallery's `landing` scene (`web/src/gallery/LandingScene.tsx`, with its text in `landingSceneData.ts` and `landingLaneData.ts`) and three drawn films, all over invented example work, so they match the shipped UI and carry no personal data.
`/gallery?scene=landing&shot=hero|tasks|quiet|prs|map|projects|attention|plain|team|pr|record|conductor|memory|browser-spec|browser-page|browser|core&theme=dark|light` opens one of the captures.
They are served from here because the README's pictures live beside the site's.

The Software Factory is one line of the plans; its link is an email to the site's contact address, because the site has no backend to receive a sign-up.
Pro carries no price, because none is decided; free covers everything a person runs themselves.
Enterprise shows no price either: its link is an email to the same contact address, and its line names only security and what a team shares (missions and memory), the paid side of the line between what a person runs and what a team shares.
Supported platforms, signing limitations, prerequisites and installation links follow [INSTALL.md](../docs/INSTALL.md).
The site has its own small CSS scale and brand palette; it does not consume or replace the product's generated UI tokens.
`assets/owls/` holds the owl character's drawn poses, which the app uses; [BRAND.md](../docs/BRAND.md#the-owl-character) owns what the character may and may not do, the header shows the blinking app icon and the favicon stays the unchanged `hide-mark.png`.
`assets/og-tree.jpg` is the link preview card of every page, the docs included (1200x630 JPEG, since some preview readers do not take WebP): the headline over the tree, with the agents' marks on a board at its foot.
A new headline or scene means rendering the card again under a new file name, since `/assets` is cached for a day and link previews cache the old address.
The landing has one look, by day; the download, privacy and support pages and the docs are dark by default, on the Owl Field palette, and follow `prefers-color-scheme` for a light variant.
