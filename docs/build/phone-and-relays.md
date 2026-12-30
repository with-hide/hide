# Phone WebAssembly, hosted phone release and relay servers

- Code: `hide-relay-protocol/`, `scripts/build-relay-wasm.sh`, `scripts/phone-release.mjs`, `scripts/relay-deploy.py`, `scripts/build-iroh-relay.sh`, `deploy/relay/`, `.github/workflows/relay-artifact.yml`, `.github/workflows/relay-deploy-check.yml`
- Index: [BUILD.md](../BUILD.md)

## Mobile relay WebAssembly

`bash scripts/build-relay-wasm.sh` builds `hide-relay-protocol` for `wasm32-unknown-unknown` from source.
The compiler comes from the root `rust-toolchain.toml`; the script installs that toolchain's WASM standard library and the exact `wasm-bindgen-cli` version matching `Cargo.lock`, with `--locked` CLI dependencies.
The script writes what the package was built from beside it (`pkg/built-from`: the crate's sources, the manifests, the lockfile, the toolchain file and the script itself) and stops at once, with no Cargo call, while that is still so; every web test, typecheck and dev server runs it first.
Before 2026-12-29 each of those ran Cargo to find out there was nothing to do.
Compiler output, binding tools and their build output all stay inside this worktree's `target/`.
In CI the installed tool, `target/relay-tools`, comes from `.github/actions/relay-tools`, keyed by that `wasm-bindgen` version and the system and saved on main by one job per system, so a web job skips the minute the install compiles for.
`scripts/tests/test_relay_tools_cache.py` reads every workflow: a job that builds the web shell, compiles the desktop package or calls `build-relay-wasm.sh` (or a script that does) must restore the tool before its first such step, and only the two `web-e2e.yml` jobs save it.
The release candidate's `phone` job is the one exception and compiles the tool itself, because it publishes to production with every action pinned to a commit and the restore is an unpinned `actions/cache` tag.
The crate retains `rlib` and `cdylib` outputs to use one standard Cargo build path for native and WASM; native verification also links the small cdylib, while consumers link the rlib.
Generated browser bindings and `relay_bg.wasm` land in ignored `hide-relay-protocol/pkg/`; no compiled binary or third-party CDN script is committed.
The library is excluded from hakari's native workspace feature union because the union includes operating-system dependencies that cannot compile for WASM; its own direct dependencies and target features remain locked.

A phone bundle first runs that script, then imports `hide-relay-protocol/web/index.ts` and loads the generated local `relay_bg.wasm` asset with its exported initializer.
The phone loader owns asset URL resolution, HTTP MIME/cache behavior and startup errors; the library owns only the shared ABI.
The web E2E lane prepares the locked binding tool and WASM in a separate bounded step before the existing five-minute shell build, including on a cold Windows runner.
Both hided and the browser therefore run one cryptographic implementation and one parser.
The public checkout builds with the pinned Rust toolchain and registry dependencies, without a private binary, credential or design tool.
`bash scripts/check-relay-protocol.sh` builds and tests both targets and their interoperability; after workspace dependency installation, `bash scripts/verify-web.sh relay-protocol typecheck` checks the TypeScript surface against the generated bindings.

## The hosted phone release

The release candidate builds and uploads its source commit's phone app to `https://app.withhide.dev/p/<PHONE_PROTOCOL>/`.
Only `.github/workflows/release-candidate.yml`, manually dispatched on protected `main`, can perform this upload; a pull request, tag or workstation does not deploy it.
The source is an exact commit already on main, built with the frozen dependency lockfile by `bash scripts/verify-web.sh web build:phone`.
The phone job uses Vercel's [prebuilt deployment](https://vercel.com/docs/cli/deploy#prebuilt) and [Build Output API](https://vercel.com/docs/build-output-api/configuration); the host does not rebuild source or add analytics.
This is a production side effect of preparing a candidate, including an RC or a candidate that later fails desktop checks.
It creates no desktop tag or Release and does not replace the operator's installed app.

The order is enforced by job dependencies: validate the main source, wait for its verify run to start, deploy and check the phone site, and write the candidate receipt only after that and the desktop packages and Mac binaries, which start right after validation because they read nothing the phone job makes.
No phone step continues on error, and the receipt has the phone job as a required dependency under GitHub's normal success condition.
Missing secrets, a failed build, a failed retention read, upload failure or failed production check prevents the receipt, so no candidate succeeds.
The publisher in `with-hide/hide-private` requires the selected candidate's current run to have succeeded, so it cannot publish a desktop release after this phone job fails.
Before the first relay release, review and update the private `release/policy.json` candidate-workflow pin to the merged main workflow containing this gate, following that repository's `release/README.md`.
Do not dispatch an older pinned candidate workflow to bypass a missing phone deployment credential.

### Deployment credentials and host setup

`scripts/phone-release.mjs` owns the required, server-only secret contract; `scripts/phone-release.env.example` contains placeholders, never credentials and never a default target.
The public repository's `phone-production` GitHub environment supplies exactly these secrets:

| Secret | Value supplied by the deployment owner |
| --- | --- |
| `PHONE_VERCEL_TOKEN` | Vercel deployment token restricted to the phone project |
| `PHONE_VERCEL_ORG_ID` | The existing Vercel team or account ID |
| `PHONE_VERCEL_PROJECT_ID` | The existing phone project ID, separate from the introduction site |

All are required; the credential check names every missing or invalid key and stops without printing values, installing dependencies or contacting the host.
Only the credential check and retention step receive all three secrets; upload receives only the token, and public confirmation receives none.
The phone job's external Actions are pinned to reviewed full commit SHAs with version comments, and neither those Actions nor the dependency installation or phone build receives deployment secrets.
The deployment owner creates the project, domain and secrets, restricts `phone-production` to main, and gives the token to that environment only.
Keep Git integration and deploy hooks disconnected, Web Analytics and Speed Insights off, and production deployment URLs publicly readable so CI can retain the previous static files.
Attach `app.withhide.dev` to this project before the first run; production confirmation uses that exact address and fails if DNS or the domain points elsewhere.
Keep the host account and GitHub account protected by two-factor authentication.
Creating resources, changing DNS and installing secrets are deployment work requiring the operator's deployment authority, separate from implementing or testing this workflow.
The scripts neither create the project nor configure its domain or secrets.

### Retention and confirmation

Every candidate's phone job holds the same `phone-production` concurrency group, with cancellation disabled, across reading the old site, upload and confirmation.
The host's edge can serve the site before for a while after the upload reports itself live, so the confirmation reads the site's two lists again, every 3 seconds up to 40 times, until they name this release, and only then checks every file (with-hide/hide#3440).
It reads the project's current production deployment through Vercel's API, then downloads from that deployment's fixed URL rather than a moving custom-domain alias.
`phone-site.json` records the source commit and every static file's size and SHA-256.
Every old `p/<n>/` and root `assets/` file is checked against that inventory and copied into the new deployment.
The new build refreshes the loader and its own protocol's entry pages and adds its assets.
Root assets include the hashed WASM and lazy JavaScript modules an already-open loader can request when the person connects after a newer deployment.
Previously referenced assets stay even when the same protocol is built again, and reusing an asset name for different bytes is refused.
`protocols.json` is recomputed as the sorted union of all retained protocol directories, each of which must have an entry page.
Only a project with no production deployment starts empty; a missing inventory, missing old asset, inconsistent protocol list or digest mismatch is a failure, never a reason to discard old bundles.
The previous source must be an ancestor of the candidate source, preventing a delayed older candidate from replacing a newer phone app.
There is no age-based deletion and no reliance on expiring Actions artifacts for retention.
The assembled site is capped at 8,192 files and 512 MiB, with at most 16 MiB per file and 30 seconds per HTTP read; exceeding a cap stops the release and asks for a host-limit review, without pruning protocols.
The caps are half of the host's own limits for one deployment (Vercel Pro: 15,000 files and 1 GB); they were 4,096 files and 256 MiB until the v1.4.0 candidates, when every build of protocol 5 retained since it began (21 builds, about 7 MiB and 117 files each) brought the site to 245 MiB.

The existing phone build's CSP is checked before upload and also installed as an HTTP header, with `frame-ancestors 'none'`, `Referrer-Policy: no-referrer` and `X-Content-Type-Options: nosniff`.
Each retained protocol bundle under `/p/<N>/` is served with the policy its own page was built with, so a newer build that changes the policy leaves older bundles' headers matching their pages; the root and shared assets take the new build's policy, and the confirmation reads every page's header against its own page.
The one exception is each protocol's `look-frame.html`, the frame an HTML View is drawn in: its own policy, which must keep `default-src`, `connect-src`, `form-action`, `frame-src` and `object-src` at `'none'` and name no `'self'`, is checked before upload and installed as its header with `frame-ancestors 'self'`, and the confirmation reads that header back ([ARCHITECTURE.md](../ARCHITECTURE.md#the-mobile-companion)).
The files a phone's system reads to open the app from a scanned pairing link, `.well-known/apple-app-site-association` for iOS and `.well-known/assetlinks.json` for Android, must say exactly what `ASSOCIATIONS` in the script says, so a file for another app, a looser one or a missing one stops the release; they are served as `application/json` with no page policy, and the confirmation reads each back with its type.
Scripts come only from the same site, with the narrow WASM compilation allowance; connections go only to the same site, `wss://relay.withhide.dev` and a computer's direct door on its tailnet name (`wss://*.ts.net:47443`, the port named once as `DIRECT_PORT` in `web/src/mobile/phoneVersion.ts`); the release check takes that policy for the current bundle and also the relay-only one for a retained older bundle (`contentPolicy` in `scripts/phone-release.mjs`).
There are no external scripts or analytics in the phone app, and an analytics-enabled or Git-linked host project is refused.
After upload, CI reads the inventory, protocol union and every listed file from `app.withhide.dev`, requiring the exact source, bytes and CSP headers before the candidate's receipt is written.
A failed confirmation can leave the newly uploaded phone site online, but the desktop release remains stopped; repair the cause and retry from main instead of publishing past it.
The 30-minute job limit bounds the whole operation, and Vercel upload has its own ten-minute limit.
The upload pins the npm-published Vercel CLI 65.10.0, whose deploy path accepts a project-scoped token when the project's GET succeeds but the owner team's GET returns `403 team_unauthorized`.
CLI 50.1.3 rejected that combination before upload with "Could not retrieve Project Settings".
Preparation still verifies the project's `id` and `accountId` before writing `.vercel/project.json`; no team-wide permission or Git integration is required.

`python3 -m unittest scripts.tests.test_phone_release scripts.tests.test_release_candidate` checks the release dependency graph, secret contract and real filesystem assembly against fixture Vercel HTTP responses.
It covers retained old files, same-protocol assets, the protocol union, missing secrets, upload prerequisites, refused rollback, corrupt or missing history, unsafe CSP and failed production confirmation, without any live upload.
The opt-in real-CLI regression installs no dependency itself and needs no credentials.
Install the two npm releases into ignored run directories with Node 22, then run:

```sh
npm install --prefix agents/runs/mission-27-phone-deploy/cli-new --ignore-scripts --no-audit --no-fund vercel@65.10.0
npm install --prefix agents/runs/mission-27-phone-deploy/cli-old --ignore-scripts --no-audit --no-fund vercel@50.1.3
PHONE_RELEASE_VERCEL_CLI="$PWD/agents/runs/mission-27-phone-deploy/cli-new/node_modules/vercel/dist/index.js" \
PHONE_RELEASE_OLD_VERCEL_CLI="$PWD/agents/runs/mission-27-phone-deploy/cli-old/node_modules/vercel/dist/index.js" \
python3 -m unittest scripts.tests.test_phone_release.PhoneReleaseCli
```

The fixture executes the workflow's deploy arguments against a loopback API using the CLI's `--api` option, with a private home and repository and a synthetic token.
It runs real preparation, verifies the current CLI matches the workflow pin, reproduces the old CLI's team-403 failure, and checks the new CLI uploads exactly the prepared file bytes and exits successfully.
A missing project, a different team error, and an upload refusal must still exit unsuccessfully; the ordinary workflow tests keep upload failure and confirmation ahead of packaging.
Without both installed CLI paths this external-binary case is explicitly skipped, while the ordinary release contract tests still run.
The existing phone browser journey checks that CSP blocks an external script.
These checks prove the release contract, not actual credentials, hosting, DNS, a live upload or a physical phone; those remain the deployment node's acceptance checks.

## Mobile relay server

Installing, updating and operating the production relay is owned by a private operations document, not this guide.
The manual `relay-artifact.yml` producer builds the phone relay from its exact protected-main dispatch SHA, and the device relay below, and retains source/run and SHA-256 evidence for both; it signs nothing and deploys nothing.

`bash scripts/verify-cargo.sh build -p hide-relay --bin hide-relay` builds the standalone memory-only server into `target/debug/hide-relay` (`.exe` on Windows).
Run `target/debug/hide-relay --listen 127.0.0.1:8787` for local clients; `/ws` accepts WebSockets and `/health` answers the uptime check.
For a deployment binary, use `bash scripts/verify-cargo.sh build --release -p hide-relay --bin hide-relay`, which keeps output in this worktree's `target/release/`.
It is a separate service and is not packaged into the desktop app.
`hide-relay --help` lists its entire configuration surface: a literal bind address and an optional trusted reverse-proxy IP.
It reads no environment override, configuration file, database, persistent state or credentials.
Its CLI parser is `hide-relay/src/config.rs`, budget authority is `limits.rs`, and [RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md) defines forwarding, proxy trust, log collection and reconnect semantics.
Ctrl+C on every system, or SIGTERM on Unix, drains the server; the operating service manager owns restarting it.
`bash scripts/verify-cargo.sh test-scoped -p hide-relay` starts private loopback listeners and real protocol clients and stops them on every exit path.

## Device relay server

The relay computers fall back to when they cannot reach each other directly is the upstream `iroh-relay` server, run as its own service beside the phone relay on the same machine and host (`deploy/relay/`), never a fork.
`deploy/relay/iroh-relay.version` pins its version; `bash scripts/build-iroh-relay.sh` builds that crates.io release with the lock file it published into `target/iroh-relay/bin/iroh-relay`, and `relay-artifact.yml` records its version and SHA-256 in the artifact's `source.json`, which `scripts/relay-deploy.py` checks before staging.
Move the pin with the workspace's `iroh`: `scripts/tests/test_relay_deploy.py` fails while `Cargo.lock` holds another `iroh-relay`.
Caddy terminates TLS for `device-relay.withhide.dev` and re-encrypts to the relay's loopback HTTPS listener (`iroh-relay.toml`); the relay answers address discovery on UDP 7842 itself with the certificate Caddy obtained, read through systemd credentials.
iroh-relay 1.5.0 does not enforce its own accept-rate settings and has no connection cap, so `iroh-relay.nft` holds both on Caddy's loopback connections, beside the per-client receive limit in `iroh-relay.toml`.
There is no per-address cap: iroh-relay sees only Caddy's address, and port 443 is shared with the phone relay, whose per-address limit is a rate of new sockets, so a cap on open connections there could refuse phone connections behind one shared NAT.
The connection cap is sized to the descriptors the shared Caddy may hold, two per device connection beside the phone relay's; the arithmetic sits beside the rule.
`iroh-relay-meter.py` runs every minute and owns whether the relay runs: it adds what the relay sent to the month from the table's counters, writes an alert event at 80% of the 300 GB cap, stops the relay at the cap until the next UTC month or `iroh-relay-meter.py resume`, and starts it once Caddy holds the certificate, again when the certificate's fingerprint changes (systemd hides the relay's own copy from the meter).
A tick that cannot count or save what the relay sent (the counters, the state or its save fail, or another tool removed the table under a running relay) stops the relay and its limits before it reports `device_relay_meter_failed`, so the cap holds on that path too; the next tick that counts and saves starts them again, and the relay's start loads the table.
`relay-deploy.py install` starts the device relay only after the phone relay is healthy; a device relay that does not come up fails an installation, which is rolled back, but not a recovery, which keeps the phone relay running and reports it. A previous release is restored on its own inventory, so a release staged before the device relay existed can still be rolled back to.
`scripts/tests/test_relay_deploy.py` checks those rules and the files agreeing with each other; `relay-deploy-check.yml` installs the real upstream release behind real Caddy, nftables and systemd on a Linux runner.
