// Public, unsigned candidate provenance. The workflow checks main ancestry;
// this boundary refuses unverified sources before any build or journey
// (`check`), and writes the receipt only for a verify run that started
// (`source`).
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";
import { releaseKind } from "./check-release-assets.mjs";
import { createHash } from "node:crypto";
import { CANDIDATE_KITS, candidateKitSources, deviceAsset, deviceKitFiles, readDeviceKit } from "../desktop/scripts/device-helpers.mjs";
import { checkReleaseBinaries, RELEASE_PROGRAMS } from "../desktop/scripts/release-binaries.mjs";

const REPOSITORY = "with-hide/hide";
const SHA = /^[a-f0-9]{40}$/;
const DECIMAL = /^[1-9][0-9]*$/;
// A verify run that has started, or has passed. A `pending` run waits behind
// another main run, and the next push to main replaces it (pr.yml's
// concurrency), so a candidate naming it could name a run that never runs:
// its builds may start, but the receipt waits for it to start
// (`awaitStartedVerification`), and a replaced run ends `cancelled`, which
// refuses it.
const STARTED = new Set(["queued", "in_progress"]);
const PENDING = "pending";
// A main merge queues its verify behind the run before it, about 15 minutes
// each (with-hide/hide-private#357); past this the queue is not moving.
export const VERIFY_START_LIMIT_MS = 45 * 60_000;
const VERIFY_POLL_MS = 30_000;

function checkVerificationIdentity(inputs, verification) {
  if (String(verification.id) !== inputs.verification_run_id
    || verification.repository?.full_name !== REPOSITORY
    || verification.path !== ".github/workflows/pr.yml" || verification.name !== "verify"
    || verification.event !== "push" || verification.head_branch !== "main"
    || verification.head_sha !== inputs.public_sha || !Array.isArray(verification.pull_requests)
    || verification.pull_requests.length !== 0) {
    throw new Error("verification_run_id must be the verify push/main run of public_sha");
  }
}

/**
 * The named verify run once it is no longer `pending`, read again every
 * `intervalMs` for at most `limitMs`. A wrong run is refused at the first
 * read; what the run became is judged by `candidateReceipt`.
 */
export async function awaitStartedVerification(inputs, read, {
  limitMs = VERIFY_START_LIMIT_MS, intervalMs = VERIFY_POLL_MS, now = Date.now, wait = sleep,
} = {}) {
  const since = now();
  for (;;) {
    const verification = await read();
    checkVerificationIdentity(inputs, verification);
    const waitedMs = now() - since;
    if (verification.status !== PENDING) return { verification, waitedMs };
    if (waitedMs + intervalMs > limitMs) {
      throw new Error(`verify run ${verification.id} still waits behind another main run after ${Math.round(waitedMs / 60_000)} minutes: `
        + "dispatch again once it runs");
    }
    await wait(intervalMs);
  }
}

/**
 * Refuses a candidate whose dispatch, inputs or named verify run cannot
 * authorize one, before any build or journey. A verify run still `pending`
 * passes here; only the receipt needs it started.
 */
export function checkCandidateSource(inputs, context, verification) {
  if (context.repository !== REPOSITORY || context.event !== "workflow_dispatch"
    || context.ref !== "refs/heads/main" || !SHA.test(context.workflowSha)
    || context.sha !== context.workflowSha) {
    throw new Error("dispatch the candidate workflow from with-hide/hide main");
  }
  releaseKind(inputs.tag);
  if (!SHA.test(inputs.public_sha)) throw new Error("public_sha must be a full lowercase commit SHA");
  for (const [key, value] of Object.entries({
    verification_run_id: inputs.verification_run_id, build_order: inputs.build_order,
    run_id: context.runId, run_attempt: context.runAttempt,
  })) {
    if (typeof value !== "string" || !DECIMAL.test(value) || !Number.isSafeInteger(Number(value))) {
      throw new Error(`${key} must be a positive safe decimal integer`);
    }
  }
  checkVerificationIdentity(inputs, verification);
  if (verification.status !== PENDING && !STARTED.has(verification.status)
    && !(verification.status === "completed" && verification.conclusion === "success")) {
    throw new Error(`verify run ${verification.id} is ${verification.status}${verification.conclusion ? `/${verification.conclusion}` : ""}: `
      + "dispatch while it is pending, runs or after it passed, never after it failed or a later main run replaced it");
  }
}

/** The source receipt, written only once the named verify run started or passed. */
export function candidateReceipt(inputs, context, verification) {
  checkCandidateSource(inputs, context, verification);
  if (verification.status === PENDING) {
    throw new Error(`verify run ${verification.id} has not started: the receipt names only a verify run that started`);
  }
  return {
    schema: 5, repository: REPOSITORY, public_sha: inputs.public_sha, tag: inputs.tag,
    build_order: inputs.build_order, verification_run_id: inputs.verification_run_id,
    workflow_sha: context.workflowSha, run_id: context.runId, run_attempt: Number(context.runAttempt),
    // No candidate calls a signed-in provider since 2026-10-27 (docs/BUILD.md,
    // Unsigned release candidates); the field stays because its consumer reads it.
    live_agents: false,
  };
}

const identityOf = (receipt) => ({ commit: receipt.public_sha, version: receipt.tag.replace(/^v/, ""), order: receipt.build_order });

/**
 * The receipt with the manifest entry of every kit this candidate made
 * (`device_kits`), read from the archives of `directory/device-bundles`
 * after the core's checks, each program required to be the byte-identical
 * build its producer recorded for the receipt's source, version and order:
 * a Linux helper's manifest, `compile (windows)`'s record. `directory` holds
 * the artifacts as `device bundles` read them (desktop/scripts/device-helpers.mjs,
 * candidateKitSources). The publisher copies these entries into the release's
 * manifest beside its Mac kit's.
 */
export function withDeviceKits(receipt, directory) {
  if (receipt.schema !== 5 || "device_kits" in receipt) throw new Error("device kits complete a schema 5 receipt once");
  const identity = identityOf(receipt);
  const bundles = path.join(directory, "device-bundles");
  const archives = CANDIDATE_KITS.map((platform) => deviceAsset(platform, identity.version)).sort();
  if (JSON.stringify(fs.readdirSync(bundles).sort()) !== JSON.stringify(archives)) {
    throw new Error(`the device bundles artifact must hold exactly ${archives.join(", ")}`);
  }
  const digest = (file) => createHash("sha256").update(fs.readFileSync(file)).digest("hex");
  const device_kits = {};
  for (const platform of CANDIDATE_KITS) {
    const entry = readDeviceKit(platform, path.join(bundles, deviceAsset(platform, identity.version)), identity.version);
    const sources = candidateKitSources(platform, identity, directory);
    for (const [name, program] of deviceKitFiles(platform)) {
      if (program && entry.files[name].sha256 !== digest(sources.get(name))) {
        throw new Error(`the ${platform} kit's ${name} differs from the build recorded for this candidate`);
      }
    }
    device_kits[platform] = entry;
  }
  return { ...receipt, device_kits };
}

/**
 * The receipt with the digests of the Mac release binaries this run compiled,
 * which the private publisher assembles, signs and notarizes without building
 * them again. `directory` holds the compile artifact as uploaded: the binaries
 * under target/release and their record under desktop/out.
 */
export function withMacosBinaries(receipt, directory) {
  if (receipt.schema !== 5 || "macos_binaries" in receipt) throw new Error("the Mac binaries complete a schema 5 receipt once");
  const record = path.join(directory, "desktop", "out", "release-binaries.json");
  checkReleaseBinaries(record, path.join(directory, "target", "release"), RELEASE_PROGRAMS, identityOf(receipt));
  return { ...receipt, macos_binaries: JSON.parse(fs.readFileSync(record, "utf8")).files };
}

// Only GitHub's runtime-injected variables are read here. Candidate inputs
// come from its event file, not a second application environment contract.
if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const [action, ...files] = process.argv.slice(2);
    const dispatch = () => {
      const event = JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
      const inputs = event.inputs ?? {};
      if (!DECIMAL.test(inputs.verification_run_id ?? "")) throw new Error("verification_run_id must be a positive decimal integer");
      const read = () => JSON.parse(execFileSync("gh", ["api", `repos/${process.env.GITHUB_REPOSITORY}/actions/runs/${inputs.verification_run_id}`],
        { encoding: "utf8", timeout: 30_000, maxBuffer: 1024 * 1024 }));
      const context = {
        repository: process.env.GITHUB_REPOSITORY, event: process.env.GITHUB_EVENT_NAME,
        ref: process.env.GITHUB_REF, sha: process.env.GITHUB_SHA,
        workflowSha: process.env.GITHUB_WORKFLOW_SHA, runId: process.env.GITHUB_RUN_ID,
        runAttempt: process.env.GITHUB_RUN_ATTEMPT,
      };
      return { inputs, read, context };
    };
    let output;
    if (action === "check" && files.length === 0) {
      const { inputs, read, context } = dispatch();
      const verification = read();
      checkCandidateSource(inputs, context, verification);
      output = `verify run ${verification.id} is ${verification.status}${verification.conclusion ? `/${verification.conclusion}` : ""}`;
    } else if (action === "source" && files.length === 0) {
      const { inputs, read, context } = dispatch();
      const { verification, waitedMs } = await awaitStartedVerification(inputs, read);
      if (waitedMs > 0 && process.env.GITHUB_STEP_SUMMARY) {
        fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY,
          `Waited ${Math.round(waitedMs / 60_000)} minutes for verify run ${verification.id} to start behind another main run.\n`);
      }
      output = JSON.stringify(candidateReceipt(inputs, context, verification));
    } else if (action === "builds" && files.length === 3) {
      output = JSON.stringify(withMacosBinaries(withDeviceKits(JSON.parse(fs.readFileSync(files[0], "utf8")), files[1]), files[2]));
    } else {
      throw new Error("usage: node scripts/release-candidate.mjs check | source | builds receipt.json device-kit-artifacts-folder macos-binaries-folder");
    }
    console.log(output);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
