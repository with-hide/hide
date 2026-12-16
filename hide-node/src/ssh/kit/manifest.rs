//! The release's device download manifest: `device-bundles.json` on the core's
//! own release, bound to the version, commit and build order this build was
//! compiled with (with-hide/hide-private#501 decision 1), or on the release a
//! local build was made after, bound to its version. No app carries it;
//! the core fetches it once and keeps it beside the kits, since a published
//! release never changes.

use super::contract::{CONTRACT, Contract};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;

/// The most a manifest may be: four kits of a few files each fit many
/// times over.
pub(super) const MAX_MANIFEST: u64 = 64 * 1024;
/// The most one kit may hold, its archive and its files each: a release
/// kit is about 300 MB unpacked (two 145 MB programs on Windows, 1.2.11).
pub(super) const MAX_KIT: u64 = 512 * 1024 * 1024;

/// What this build was compiled as: the identity a release's manifest must
/// name before any of its kits is fetched. The daemon passes its own
/// (`hided::VERSION`, `hided::cli::COMMIT`, `hided::cli::ORDER`); nothing
/// here derives it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReleaseIdentity {
    pub version: &'static str,
    /// `None` for a build made outside a checkout, which has no release.
    pub commit: Option<&'static str>,
    /// 0 for a build no package numbered.
    pub order: u64,
}

impl ReleaseIdentity {
    /// Whether CI or a fixture built this only to test it: `pr.yml` names
    /// its packages `0.0.0-ci.<run>` and `nightly.yml` `0.0.0-nightly.<run>`,
    /// versions no release or release candidate takes.
    pub fn is_test_build(&self) -> bool {
        self.version.starts_with("0.0.0-")
    }

    /// The release this build takes another platform's kit from: its own,
    /// when one was published for it; for a local build, named
    /// `<release>-main.<commit>` after the newest release behind it
    /// (`desktop/scripts/build-identity.mjs`), that release; and none for a
    /// test build, a build with no commit and one no package numbered
    /// (a plain `cargo build --release`, which carries the crate's own
    /// version).
    pub(super) fn kit_release(&self) -> Option<KitRelease<'_>> {
        if self.is_test_build() || self.commit.is_none() || self.order == 0 {
            return None;
        }
        // The release's own manifest refuses a name no release has, before
        // any archive.
        match self.version.split_once("-main.") {
            None => Some(KitRelease::Own(self)),
            Some((release, _)) => (!release.is_empty()).then_some(KitRelease::Base(release)),
        }
    }
}

/// The release a device's kit is taken from, and what its manifest must
/// name before any of its kits is fetched.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum KitRelease<'a> {
    /// This build's own release: its manifest names this build's version,
    /// commit and build order.
    Own(&'a ReleaseIdentity),
    /// The release a local build was made after (`1.3.1` for
    /// `1.3.1-main.<commit>`): its manifest names that version, from
    /// whichever commit and build order it was published. Its device runs
    /// that release's programs, which this build reaches only while both
    /// speak one node protocol.
    Base(&'a str),
}

impl KitRelease<'_> {
    /// The release's version: the folder its assets are published in and
    /// the name its kits carry.
    pub(super) fn version(&self) -> &str {
        match self {
            Self::Own(identity) => identity.version,
            Self::Base(version) => version,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub format: u32,
    pub version: String,
    pub commit: String,
    pub order: String,
    pub platforms: BTreeMap<String, Bundle>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bundle {
    pub asset: String,
    pub sha256: String,
    pub size: u64,
    pub files: BTreeMap<String, Program>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Program {
    pub sha256: String,
    pub size: u64,
}

impl Manifest {
    /// `bytes` as the manifest of `release`: whole by the contract, and
    /// naming that release.
    pub fn read(bytes: &[u8], release: &KitRelease) -> Result<Self> {
        let manifest: Self =
            serde_json::from_slice(bytes).context("The device download manifest is invalid")?;
        manifest.validate(&CONTRACT)?;
        manifest.belongs_to(release)?;
        Ok(manifest)
    }

    fn belongs_to(&self, release: &KitRelease) -> Result<()> {
        let named = match release {
            KitRelease::Own(identity) => {
                self.version == identity.version
                    && Some(self.commit.as_str()) == identity.commit
                    && self.order == identity.order.to_string()
            }
            KitRelease::Base(version) => self.version == *version,
        };
        ensure!(
            named,
            "The release's device download manifest names another build ({} {} order {}) than release {}",
            self.version,
            &self.commit[..12],
            self.order,
            release.version()
        );
        Ok(())
    }

    fn validate(&self, contract: &Contract) -> Result<()> {
        ensure!(
            self.format == contract.format,
            "Unsupported device download manifest format {}",
            self.format
        );
        ensure!(
            self.commit.len() == 40
                && self
                    .commit
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                && !self.order.is_empty()
                && self.order.bytes().all(|c| c.is_ascii_digit()),
            "Invalid device build identity"
        );
        ensure!(
            self.platforms.len() == contract.kits.len()
                && contract.kits.keys().all(|p| self.platforms.contains_key(p)),
            "The device download manifest does not carry exactly the kits this build knows"
        );
        for (platform, bundle) in &self.platforms {
            let kit = &contract.kits[platform];
            ensure!(
                bundle.asset == contract.asset(platform, &self.version),
                "Device asset name does not match its release"
            );
            check_digest(&bundle.sha256)?;
            ensure!(
                bundle.size > 0 && bundle.size <= MAX_KIT,
                "Device archive is over its size limit"
            );
            let files = kit.files(&contract.programs);
            ensure!(
                bundle.files.len() == files.len()
                    && files.keys().all(|name| bundle.files.contains_key(name)),
                "The {platform} device kit does not carry exactly its contract's files"
            );
            let mut total = 0;
            for (name, file) in &bundle.files {
                check_digest(&file.sha256)?;
                // A program has at least its header; a runtime file may be
                // small, but never empty.
                let least = if files[name] { 64 } else { 1 };
                ensure!(
                    file.size >= least && file.size <= MAX_KIT,
                    "Device file {name} has an invalid size"
                );
                total += file.size;
            }
            ensure!(total <= MAX_KIT, "Device kit is over its size limit");
        }
        Ok(())
    }
}

fn check_digest(digest: &str) -> Result<()> {
    ensure!(
        digest.len() == 64
            && digest
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "Invalid device digest"
    );
    Ok(())
}
