//! Which programs a device gets, by one rule on every core
//! (with-hide/hide-private#501): a developer's `<name>-<os>-<arch>` file
//! first, then, for the core's own platform only, its own programs under
//! their system's names, each part on its own; and when neither holds the
//! helper, the release's kit for any platform the contract carries: the
//! build's own release, or for a local build the release it was made after
//! (`KitRelease`), which it reaches while the two speak one node protocol.
//! This runs
//! on the connection worker, never under the runtime mutex, and the bounded
//! synchronous download cannot outlive that worker.

use super::super::{
    CLI_NAME, EstablishError, HELPER_NAME, HOLDER_NAME, HOOKS_NAME, HelperPackages, Payload,
    device_program, platform_label, read_package,
};
use hide_node_link::device::UnsupportedCause;
use hide_node_link::protocol::PROTOCOL_VERSION;

use super::cache;
use super::contract::{CONTRACT, admit};
use super::manifest::KitRelease;
use hide_kit::holders::CONPTY_SOURCE;
use std::path::PathBuf;

/// Where the core's own release keeps its assets.
const RELEASES: &str = "https://github.com/with-hide/hide/releases/download";

/// Where a device's programs come from.
enum Source<'a> {
    /// This build's folder: a developer's files, or the core's own programs
    /// for its own platform.
    Local,
    /// The kit of a release, for another platform.
    Release(KitRelease<'a>),
}

impl HelperPackages {
    /// The build for `os`/`arch` (Rust's names: `macos`, `aarch64`). A
    /// `hided-<os>-<arch>` file wins; the daemon's own program (`hided`,
    /// `hided.exe` on Windows) is accepted only for this daemon's own
    /// platform, which is what the package and a development build carry.
    pub fn find(&self, os: &str, arch: &str) -> Result<PathBuf, String> {
        self.find_built_program(HELPER_NAME, os, arch).map_err(|()| {
            format!(
                "This Hide build does not include the device helper for {} {arch}; files and Git on this device stay unavailable until a build that packages it is installed",
                platform_label(os)
            )
        })
    }

    fn source(&self, os: &str, arch: &str) -> Result<Source<'_>, EstablishError> {
        if self.find_built_program(HELPER_NAME, os, arch).is_ok() {
            return Ok(Source::Local);
        }
        // A build never takes its own platform's programs from a release:
        // they would be another build's.
        let own = os == std::env::consts::OS && arch == std::env::consts::ARCH;
        if own || CONTRACT.kit(os, arch).is_none() {
            // This platform's programs come only from this build; another
            // platform without a kit gets none from anywhere.
            let cause = if own {
                UnsupportedCause::Build
            } else {
                UnsupportedCause::Platform
            };
            return Err(EstablishError::unsupported(
                cause,
                self.find(os, arch).unwrap_err(),
            ));
        }
        let Some(release) = self.release.kit_release() else {
            return Err(EstablishError::unsupported(
                UnsupportedCause::Build,
                format!(
                    "This Hide build ({}) has no published release to download the {} {arch} device kit from; put that device's programs in {} as <name>-{os}-{arch} (desktop/scripts/device-helpers.mjs stage unpacks a release or CI kit there)",
                    self.release.version,
                    platform_label(os),
                    self.folder()
                ),
            ));
        };
        Ok(Source::Release(release))
    }

    fn folder(&self) -> String {
        self.directory.as_ref().map_or_else(
            || "this build's folder".to_owned(),
            |dir| dir.display().to_string(),
        )
    }

    /// Why this build cannot reach a node of `os`/`arch` that speaks
    /// `protocol`, when the programs it sent there are the release's a local
    /// build was made after: that release speaks the node protocol it was
    /// published with, and the build reaches it again only once a release
    /// that speaks this build's is out, or its own programs for that
    /// platform are in its folder. `None` when the programs were this
    /// build's own, which the caller refuses in its own words.
    pub(in crate::ssh) fn base_release_refusal(
        &self,
        os: &str,
        arch: &str,
        protocol: u32,
    ) -> Option<EstablishError> {
        let Ok(Source::Release(KitRelease::Base(release))) = self.source(os, arch) else {
            return None;
        };
        Some(EstablishError::unsupported(
            UnsupportedCause::Build,
            format!(
                "This Hide build ({}) runs release {release}'s programs on this {} {arch} device, which speak node protocol {protocol} where this build speaks {PROTOCOL_VERSION}; it connects once a release that speaks {PROTOCOL_VERSION} is published, or with this build's programs in {} as <name>-{os}-{arch} (desktop/scripts/device-helpers.mjs stage unpacks a CI kit there)",
                self.release.version,
                platform_label(os),
                self.folder()
            ),
        ))
    }

    /// `release`'s kit for `os`/`arch`, every file of it.
    fn release_kit(
        &self,
        release: &KitRelease,
        os: &str,
        arch: &str,
    ) -> Result<Payload, EstablishError> {
        let failed = |error: anyhow::Error| EstablishError::Download {
            os: os.to_owned(),
            arch: arch.to_owned(),
            reason: format!("Device kit download failed: {error:#}. Retry the device connection"),
        };
        let home = hide_platform::host::home_dir().map_err(|error| {
            failed(anyhow::Error::new(error).context("The device cache home is unavailable"))
        })?;
        let base = format!("{RELEASES}/v{}", release.version());
        let files =
            cache::load(release, os, arch, &home, &base, &cache::RELEASE).map_err(failed)?;
        Ok(Payload {
            files,
            missing: Vec::new(),
        })
    }

    /// What a device of `os`/`arch` gets: the helper, the kit's parts, the
    /// pane holder, which runs the device's panes for the core's own
    /// engine, and the runtime files its kit names, on Windows the ConPTY
    /// runtime the holder loads.
    pub(in crate::ssh) fn payload_for(
        &self,
        os: &str,
        arch: &str,
    ) -> Result<Payload, EstablishError> {
        if let Source::Release(release) = self.source(os, arch)? {
            return self.release_kit(&release, os, arch);
        }
        let kit = admit(os, arch, platform_label(os))
            .map_err(|reason| EstablishError::unsupported(UnsupportedCause::Platform, reason))?;
        let mut payload = self.local(os, arch)?;
        // A build that does not carry the holder for the device's system
        // connects nothing rather than a node that could run no pane.
        let holder = self.find_built_program(HOLDER_NAME, os, arch).map_err(|()| {
            EstablishError::unsupported(UnsupportedCause::Build, format!(
                "This Hide build does not include the pane holder for {} {arch}; the core's own engine cannot run this device's panes",
                platform_label(os)
            ))
        })?;
        payload.files.push(
            read_package(&device_program(HOLDER_NAME, os), &holder, os, arch).map_err(
                |reason| {
                    EstablishError::install(hide_node_link::device::InstallStop::Local, reason)
                },
            )?,
        );
        // A kit's runtime is the holder's pinned ConPTY runtime (Windows),
        // which it loads from the folder beside the node's program
        // (`hide_kit::holders`): each file the contract names, the same
        // files a release kit carries, and nothing else in the folder.
        if !kit.runtime.is_empty() {
            let lacks = |what: &str| {
                EstablishError::unsupported(
                    UnsupportedCause::Build,
                    format!(
                        "This Hide build does not include the pane holder's ConPTY runtime{what} for {} {arch}; the core's own engine cannot run this device's panes",
                        platform_label(os)
                    ),
                )
            };
            let folder = self
                .find_built_folder(CONPTY_SOURCE, os, arch)
                .map_err(|()| lacks(""))?;
            for path in kit.runtime.keys() {
                let file = path
                    .strip_prefix(CONPTY_SOURCE)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .map(|rest| folder.join(rest))
                    .filter(|file| file.is_file())
                    .ok_or_else(|| lacks(&format!(" file {path}")))?;
                payload
                    .files
                    .push(read_package(path, &file, os, arch).map_err(|reason| {
                        EstablishError::install(hide_node_link::device::InstallStop::Local, reason)
                    })?);
            }
        }
        Ok(payload)
    }

    /// The helper and the kit's parts from this build's folder, each found
    /// by the same rule as the helper: a build without its pane holder and
    /// runtime, which no machine gets alone ([`Self::payload_for`]). A part
    /// the folder does not carry is left out and named, and the kit on the
    /// device reports it as missing from the build.
    pub(in crate::ssh) fn local(&self, os: &str, arch: &str) -> Result<Payload, EstablishError> {
        let helper = self
            .find(os, arch)
            .map_err(|reason| EstablishError::unsupported(UnsupportedCause::Build, reason))?;
        let helper = read_package(&device_program(HELPER_NAME, os), &helper, os, arch).map_err(
            |reason| EstablishError::install(hide_node_link::device::InstallStop::Local, reason),
        )?;
        let mut payload = Payload {
            files: vec![helper],
            missing: Vec::new(),
        };
        for name in [CLI_NAME, HOOKS_NAME] {
            match self.find_built_program(name, os, arch) {
                Ok(path) => match read_package(&device_program(name, os), &path, os, arch) {
                    Ok(package) => payload.files.push(package),
                    Err(reason) => payload.missing.push(reason),
                },
                Err(()) => payload.missing.push(format!(
                    "This Hide build does not include {name} for {} {arch}",
                    platform_label(os)
                )),
            }
        }
        Ok(payload)
    }

    /// The program `name` for `os`/`arch`, by the helper's rule: this build's
    /// own copy carries its system's program name (`hided.exe` on Windows),
    /// as the package and a development build name it.
    fn find_built_program(&self, name: &str, os: &str, arch: &str) -> Result<PathBuf, ()> {
        self.find_named(name, &device_program(name, os), os, arch)
    }

    /// The folder `name` for `os`/`arch`, by the helper's rule: a folder has
    /// the same name on every system (`holder-conpty`).
    fn find_built_folder(&self, name: &str, os: &str, arch: &str) -> Result<PathBuf, ()> {
        self.find_named(name, name, os, arch)
    }

    /// A developer's `<name>-<os>-<arch>` first; for this daemon's own
    /// platform only, then the file or folder `own` beside it.
    fn find_named(&self, name: &str, own: &str, os: &str, arch: &str) -> Result<PathBuf, ()> {
        let directory = self.directory.as_ref().ok_or(())?;
        let named = directory.join(format!("{name}-{os}-{arch}"));
        if named.exists() {
            return Ok(named);
        }
        let own = directory.join(own);
        if os == std::env::consts::OS && arch == std::env::consts::ARCH && own.exists() {
            return Ok(own);
        }
        Err(())
    }
}
