//! The script files Hide owns in an agent's own extension folder: the one
//! extension Pi, omp and Gajae-Code share (`crate::pi_extension`), Hermes's plugin
//! (`crate::hermes_plugin`), OpenCode's (`crate::opencode_plugin`), and the
//! one builds before 1.3.0 wrote for OpenCode, which today's takes the place
//! of ([`RetiredPlugin`]).
//!
//! These agents have no command hook. Their extension point is a module the
//! agent loads from a folder at startup and runs inside its own process, so
//! Hide's instrumentation for them is that module: it asks this crate's
//! helper (`hide-agent-hooks <agent> <operation>`, `src/plugin/helper.rs`)
//! and does nothing outside a pane Hide manages or once the helper is gone.
//!
//! The file is Hide's alone, so ownership is the file's first line:
//! `// <marker>@<version> sha256=<hash of the rest>`, the comment written as
//! the file's language writes one ([`Language`]). A file without it is
//! someone else's and is never touched; a file whose rest no longer hashes to
//! it was edited by the operator, and stays until Reinstall. Hide never
//! creates the agent's own folder: the extension folder is made only inside
//! one the agent (or the operator) already made.
//!
//! Each Hide installation on an account writes its own files: the desktop
//! app's names are the ones earlier builds wrote, and another installation's
//! (a device helper's) carry its mark (`route::mark`). Both load in the same
//! agent, and the one whose installation did not start the pane gets nothing
//! from its helper (docs/agent-hooks.md, More than one Hide on an account).
//!
//! An agent's plugin can be more than one file (`Plugin`). They are judged,
//! written and taken out together, so a pass never leaves one version's file
//! beside another's. An agent that loads only the plugins its settings name
//! has Hide's name put in that list and taken out of it with the files
//! ([`Listing`]), and nothing else there is touched.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::account::AccountAt;
use crate::route::HookTarget;
use crate::yaml_list::{self, ListAt};
use hide_agent_adapter::PluginDialect;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// The placeholder of the helper's path, written as a JSON string, which is a
/// string of JavaScript and of Python alike.
const HELPER_PLACEHOLDER: &str = "__HIDE_HELPER__";

/// How long every script of Hide's waits for each of its questions, in
/// milliseconds, after which it gives the question up and the agent goes on:
/// the hosts themselves wait far longer or for ever. The helper answers inside
/// them (`src/plugin/helper.rs`).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Budgets {
    /// A prompt, which is held for the answer.
    pub prompt: u64,
    /// A tool call, which is held for the guards.
    pub tool: u64,
    /// A tool's result, which is held for the letters due.
    pub letters: u64,
    /// The guidance a session starts with, read beside its first turn.
    pub start: u64,
    /// What a script only tells: a turn, a count, a letter received.
    pub report: u64,
}

pub const BUDGETS: Budgets = Budgets {
    prompt: 1_850,
    tool: 2_500,
    letters: 1_500,
    start: 8_000,
    report: 2_000,
};

/// The guards' look at a tool call before a script starts the helper for it,
/// the one text of every script that is JavaScript. Hermes's plugin does the
/// same in Python.
const GUARD_LOOK: &str = include_str!("plugin/guard_look.js");

/// How a script starts its helper and reads its answer, with what it does to
/// the text it hands over: the one text of every script that is JavaScript.
const HELPER_CALL: &str = include_str!("plugin/helper_call.js");

/// What a plugin's file is written in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Language {
    JavaScript,
    Python,
    /// A manifest, which names no helper.
    Yaml,
}

impl Language {
    /// How a comment line starts.
    const fn comment(self) -> &'static str {
        match self {
            Self::JavaScript => "// ",
            Self::Python | Self::Yaml => "# ",
        }
    }

    /// The line of a template that names the helper, around its name.
    const fn helper_line(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::JavaScript => Some(("const HELPER = ", ";")),
            Self::Python => Some(("HELPER = ", "")),
            Self::Yaml => None,
        }
    }
}

/// One agent's script file: where it goes, the marker that proves it is
/// Hide's, and the template it is made from.
#[derive(Debug)]
pub struct PluginFile {
    /// The agent's name in a sentence.
    pub agent: &'static str,
    /// What the agent calls the file (`PluginDialect::noun`).
    pub noun: &'static str,
    pub language: Language,
    /// Hide's own folder inside the agent's that holds the file, for an agent
    /// whose plugin is a folder. It carries the installation's mark in the
    /// file's place, and its name is the plugin's (`__HIDE_NAME__`).
    pub own_folder: Option<&'static str>,
    /// The marker's name on the file's first line.
    pub source_name: &'static str,
    /// Raised when the file's text changes.
    pub version: u32,
    /// The oldest version the helper still answers: an agent runs the script
    /// it loaded until it is started again.
    pub oldest_answered: u32,
    /// The agent whose own folder holds the file: its default account's
    /// (`AccountPath::State`), which Hide never creates, and the folder in
    /// it the agent loads scripts from (`AccountPath::Plugins`), which Hide
    /// may create.
    pub config: hide_agent_adapter::AgentId,
    /// The file's name inside its folder.
    pub file_name: &'static str,
    /// The script, with `__HIDE_HELPER__` where the helper's path goes.
    pub template: &'static str,
    /// Further placeholders and the JavaScript each one becomes.
    pub constants: &'static [(&'static str, &'static str)],
}

/// An agent's plugin as the kit keeps it: every file Hide writes for it, the
/// first the one Settings names.
#[derive(Debug)]
pub struct Plugin {
    pub files: &'static [PluginFile],
    /// Where the agent's settings name the plugins it loads, for an agent that
    /// loads no other.
    pub listing: Option<Listing>,
    /// What an earlier Hide wrote for the same agent under other names, which
    /// would run beside this one: writing this plugin takes it out.
    pub replaces: Option<&'static RetiredPlugin>,
}

/// The lists of an agent's settings file its plugins are turned on and off
/// in: YAML, in the agent's own folder. A name in `off` is off whatever `on`
/// says; the agent's own command writes it there.
#[derive(Clone, Copy, Debug)]
pub struct Listing {
    pub file: &'static str,
    pub on: ListAt,
    pub off: ListAt,
}

/// The plugin `dialect` names.
pub fn of(dialect: PluginDialect) -> &'static Plugin {
    match dialect {
        PluginDialect::Pi => &crate::pi_extension::PI_PLUGIN,
        PluginDialect::Omp => &crate::pi_extension::OMP_PLUGIN,
        PluginDialect::Gjc => &crate::pi_extension::GJC_PLUGIN,
        PluginDialect::Hermes => &crate::hermes_plugin::PLUGIN,
        PluginDialect::OpenCode => &crate::opencode_plugin::PLUGIN,
    }
}

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What is at the file's path, before the kit decides anything.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PluginObserved {
    /// The agent has not made its own folder, so there is nowhere to put the
    /// file yet.
    ConfigAbsent,
    Missing,
    /// This build's file for this helper.
    Current,
    /// Hide's file, unedited, but not this build's; the sentence says what is
    /// there. A pass replaces it.
    Stale(String),
    /// Hide's marker over a body that no longer hashes to it: the operator
    /// edited it. A pass leaves it and only Reinstall puts Hide's back.
    Edited,
    /// A file there that Hide did not write, by its name inside the agent's
    /// folder; it is left as it is.
    Foreign(String),
    Unreadable(String),
}

impl PluginObserved {
    /// How much a file's state decides its plugin's: the plugin reads as its
    /// worst file, so one Hide may not touch holds every file back, an edit
    /// waits for Reinstall, and an old or missing file is put right by a pass.
    fn weight(&self) -> u8 {
        match self {
            Self::Current => 0,
            Self::Missing => 1,
            Self::Stale(_) => 2,
            Self::Edited => 3,
            Self::Foreign(_) => 4,
            Self::Unreadable(_) => 5,
            Self::ConfigAbsent => 6,
        }
    }
}

impl Plugin {
    /// The file Settings names: the one the agent's own listing shows.
    pub fn entry(&self) -> &'static PluginFile {
        &self.files[0]
    }

    pub fn agent(&self) -> &'static str {
        self.entry().agent
    }

    pub fn noun(&self) -> &'static str {
        self.entry().noun
    }

    pub fn config_directory<'h>(&self, at: impl Into<AccountAt<'h>>) -> PathBuf {
        self.entry().config_directory(at)
    }

    pub fn path<'h>(&self, at: impl Into<AccountAt<'h>>, install: Option<&str>) -> PathBuf {
        self.entry().path(at, install)
    }

    /// Judges the plugin by its worst file. Hide's files under a name the
    /// agent's settings do not turn on are the operator's change, as an edit
    /// is; settings the agent has not written yet leave nowhere to turn the
    /// plugin on.
    pub fn observe<'a, 'h>(
        &self,
        at: impl Into<AccountAt<'h>>,
        helper: impl Into<HookTarget<'a>>,
    ) -> PluginObserved {
        let at = at.into();
        let helper = helper.into();
        let files = self
            .files
            .iter()
            .map(|file| file.observe(at, helper))
            .chain(self.earlier(at, helper.install()))
            .max_by_key(PluginObserved::weight)
            .expect("a plugin has a file");
        let Some(listing) = self.listing else {
            return files;
        };
        match (self.listed(at, helper.install(), listing), files) {
            (_, files @ (PluginObserved::ConfigAbsent | PluginObserved::Foreign(_))) => files,
            (Err(reason), _) => PluginObserved::Unreadable(reason),
            (Ok(None), _) => PluginObserved::ConfigAbsent,
            (Ok(Some(false)), PluginObserved::Current | PluginObserved::Stale(_)) => {
                PluginObserved::Edited
            }
            (Ok(Some(_)), files) => files,
        }
    }

    /// How the plugin this one replaces makes it read, where that one is still
    /// there: a pass takes it out for this one, unless the operator edited it,
    /// which Reinstall answers as it does an edit of this one.
    fn earlier(&self, at: AccountAt<'_>, install: Option<&str>) -> Option<PluginObserved> {
        let folder = self.entry().scripts_directory(at);
        match self.replaces?.owner(&folder, install) {
            Ok(Owner::Hide) => Some(PluginObserved::Stale(format!(
                "the {} an earlier Hide wrote is still there",
                self.noun()
            ))),
            Ok(Owner::Edited) => Some(PluginObserved::Edited),
            Ok(Owner::Absent | Owner::Other) => None,
            Err(reason) => Some(PluginObserved::Unreadable(reason)),
        }
    }

    /// The agent's settings file that turns the plugin on, for an agent that
    /// loads only the ones its settings list.
    pub fn settings<'h>(&self, at: impl Into<AccountAt<'h>>) -> Option<PathBuf> {
        let listing = self.listing?;
        Some(self.config_directory(at).join(listing.file))
    }

    /// The name the agent knows the plugin of installation `install` by.
    fn name(&self, install: Option<&str>) -> String {
        named(self.entry().own_folder.unwrap_or("hide"), install)
    }

    /// Whether the agent's settings turn the plugin on; `None` before the
    /// agent has written any.
    fn listed(
        &self,
        at: AccountAt<'_>,
        install: Option<&str>,
        listing: Listing,
    ) -> Result<Option<bool>, String> {
        let path = self.config_directory(at).join(listing.file);
        let Some(text) = read_settings(&path)? else {
            return Ok(None);
        };
        let name = self.name(install);
        let holds = |list| {
            yaml_list::holds(&text, list, &name).map_err(|why| format!("{}: {why}", path.display()))
        };
        Ok(Some(holds(listing.on)? && !holds(listing.off)?))
    }

    /// Turns the plugin on or off in the agent's settings. True when they
    /// changed.
    fn list(&self, at: AccountAt<'_>, install: Option<&str>, on: bool) -> Result<bool, String> {
        let Some(listing) = self.listing else {
            return Ok(false);
        };
        let path = self.config_directory(at).join(listing.file);
        let Some(text) = read_settings(&path)? else {
            return if on {
                Err(format!(
                    "{} does not exist; the {} is turned on once {} has made it",
                    path.display(),
                    self.noun(),
                    self.agent()
                ))
            } else {
                Ok(false)
            };
        };
        let name = self.name(install);
        let edited = if on {
            yaml_list::remove(&text, listing.off, &name)
                .and_then(|text| yaml_list::add(&text, listing.on, &name))
        } else {
            yaml_list::remove(&text, listing.on, &name)
        }
        .map_err(|why| format!("{}: {why}", path.display()))?;
        if edited == text {
            return Ok(false);
        }
        // A link to the settings stays one: the file it names is replaced.
        let target = hide_platform::fs::identity::canonical(&path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        if read_settings(&path)?.as_deref() != Some(text.as_str()) {
            return Err(format!(
                "{} changed while Hide was editing it; retry",
                path.display()
            ));
        }
        hide_platform::fs::atomic::write_file(
            &target,
            edited.as_bytes(),
            hide_platform::fs::Access::KeepOrPrivate,
        )
        .map(|_| true)
        .map_err(|error| format!("{} could not be written: {error}", path.display()))
    }

    /// Writes this build's files once none of them refuses: a file Hide did
    /// not write anywhere in the plugin leaves every file as it was. True
    /// when a file changed.
    pub fn install<'a, 'h>(
        &self,
        at: impl Into<AccountAt<'h>>,
        helper: impl Into<HookTarget<'a>>,
    ) -> Result<bool, String> {
        let at = at.into();
        let helper = helper.into();
        for file in self.files {
            file.refusal(at, &file.observe(at, helper), helper.install())?;
        }
        // The settings first: files the settings do not turn on would read as
        // the operator's change, and a name without its files loads nothing.
        let listed = self.list(at, helper.install(), true)?;
        let mut changed = listed;
        if let Some(earlier) = self.replaces {
            changed |= earlier.take_out(
                &self.entry().scripts_directory(at),
                helper.install(),
                &[Owner::Hide, Owner::Edited],
            )?;
        }
        for file in self.files {
            changed |= file.install(at, helper).inspect_err(|_| {
                // A name whose files could not be written goes with them.
                if listed {
                    let _ = self.list(at, helper.install(), false);
                }
            })?;
        }
        // An earlier build of this installation wrote the app's names; its
        // files run this helper, and would answer beside the new ones.
        if helper
            .install()
            .is_some_and(|install| crate::route::mark(install).is_some())
            && self.files.iter().all(|file| file.earlier_is(at, &helper))
        {
            changed |= self.remove_files(at, None)?;
        }
        Ok(changed)
    }

    /// Takes Hide's unedited files out, and Hide's own folder once nothing is
    /// left in it. An edit makes the plugin the operator's, so every file of
    /// it stays and no half is left without the other; a file Hide did not
    /// write stays too, and so does the folder that holds it. True when a
    /// file went.
    pub fn remove<'h>(
        &self,
        at: impl Into<AccountAt<'h>>,
        install: Option<&str>,
    ) -> Result<bool, String> {
        let at = at.into();
        // Hide's trust entries go whether or not the operator edited the
        // file: they are Hide's, and nothing else takes them out. A
        // profile's account has its trust taken out by the kit, which
        // judges that account's file first (`hide_kit` targets). A guest's
        // installation leaves them: the record is the account's one, kept
        // by the account's own Hide for the worktrees it made.
        // The folder trust Hide records for the agent, when its definition
        // declares a trust file (`folder_trust::Agent::of_kind`), goes with
        // the plugin: switching the agent off and removing Hide from the
        // machine both remove the plugin.
        let guest = install.is_some_and(crate::route::is_guest_install);
        let trust = self
            .files
            .first()
            .and_then(|file| crate::folder_trust::Agent::of_kind(file.config.adapter().id));
        let forgotten = match trust {
            Some(agent) if at.is_default() && !guest => crate::folder_trust::forget_all(
                agent,
                at.home(),
                crate::folder_trust::Tools::none(),
            )
            .map_err(|failure| failure.message())?,
            Some(_) | None => 0,
        };
        Ok(self.remove_files(at, install)? || forgotten > 0)
    }

    /// Takes the installation `install`'s unedited files out, unless one of
    /// them is edited, and its name out of the settings either way, so the
    /// agent loads it no more. True when anything went.
    fn remove_files(&self, at: AccountAt<'_>, install: Option<&str>) -> Result<bool, String> {
        let owners = self
            .files
            .iter()
            .map(|file| file.owner(at, install))
            .collect::<Result<Vec<_>, _>>()?;
        // Another plugin of the same name keeps its place in the settings,
        // whether it stands in this folder or comes from elsewhere.
        let ours = [Owner::Hide, Owner::Edited]
            .iter()
            .any(|owner| owners.contains(owner));
        let mut removed =
            ours && !owners.contains(&Owner::Other) && self.list(at, install, false)?;
        if owners.contains(&Owner::Edited) {
            return Ok(removed);
        }
        for file in self.files {
            removed |= file.remove(at, install)?;
        }
        for file in self.files.iter().filter(|file| file.own_folder.is_some()) {
            remove_if_empty(&file.folder(at, install))?;
        }
        if let Some(earlier) = self.replaces {
            removed |= earlier.remove(&self.entry().scripts_directory(at), install)?;
        }
        Ok(removed)
    }
}

/// An agent's settings file, `None` when there is none.
fn read_settings(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{} could not be read: {error}", path.display())),
    }
}

/// Whose the file at a plugin file's path is, read without judging its
/// version or helper.
#[derive(Debug, Eq, PartialEq)]
enum Owner {
    Absent,
    /// Hide's, as Hide wrote it.
    Hide,
    /// Hide's marker over a body that no longer hashes to it.
    Edited,
    Other,
}

/// `name` as the installation `install` writes it: as it is for the app, and
/// with the installation's mark before its extension for another.
fn named(name: &str, install: Option<&str>) -> String {
    match install.and_then(crate::route::mark) {
        None => name.to_owned(),
        Some(mark) => match name.rsplit_once('.') {
            Some((stem, extension)) => format!("{stem}-{mark}.{extension}"),
            None => format!("{name}-{mark}"),
        },
    }
}

/// Removes `folder` when it holds nothing.
fn remove_if_empty(folder: &Path) -> Result<(), String> {
    match std::fs::read_dir(folder) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                return Ok(());
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{} could not be read: {error}", folder.display())),
    }
    std::fs::remove_dir(folder)
        .map_err(|error| format!("{} could not be removed: {error}", folder.display()))
}

impl PluginFile {
    /// The agent's own folder.
    pub fn config_directory<'h>(&self, at: impl Into<AccountAt<'h>>) -> PathBuf {
        at.into().place(
            self.config.adapter(),
            hide_agent_adapter::AccountPath::State,
        )
    }

    /// The folder in it the agent loads scripts from.
    pub fn scripts_directory<'h>(&self, at: impl Into<AccountAt<'h>>) -> PathBuf {
        at.into().place(
            self.config.adapter(),
            hide_agent_adapter::AccountPath::Plugins,
        )
    }

    /// The folder that holds the file: Hide's own in it, for an agent whose
    /// plugin is a folder.
    fn folder<'h>(&self, at: impl Into<AccountAt<'h>>, install: Option<&str>) -> PathBuf {
        let scripts = self.scripts_directory(at);
        match self.own_folder {
            Some(own) => scripts.join(named(own, install)),
            None => scripts,
        }
    }

    /// Where the installation `install` keeps this file: its name, or its own
    /// folder's, carries the installation's mark.
    pub fn path<'h>(&self, at: impl Into<AccountAt<'h>>, install: Option<&str>) -> PathBuf {
        self.scripts_directory(at).join(self.name(install))
    }

    /// The file's name inside the agent's folder, as a sentence names it.
    pub fn name(&self, install: Option<&str>) -> String {
        match self.own_folder {
            Some(own) => format!("{}/{}", named(own, install), self.file_name),
            None => named(self.file_name, install),
        }
    }

    /// Whether the file at the app's name is an earlier build's of the
    /// installation whose helper is `helper`: Hide's, unedited, and running
    /// that helper. A missing one is too, so a plugin of several files is
    /// judged by those that are there.
    fn earlier_is(&self, at: AccountAt<'_>, helper: &HookTarget<'_>) -> bool {
        let Ok(text) = std::fs::read_to_string(self.path(at, None)) else {
            return true;
        };
        let (first, body) = text.split_once('\n').unwrap_or((text.as_str(), ""));
        self.marker(first)
            .is_some_and(|(_, hash)| digest(body).eq_ignore_ascii_case(hash))
            && (self.helper_line().is_none()
                || self
                    .helper_of(body)
                    .is_some_and(|found| Path::new(&found) == &**helper))
    }

    /// The line of this file that names the helper, around its name; none for a
    /// manifest and for a half that takes it from the other's file.
    fn helper_line(&self) -> Option<(&'static str, &'static str)> {
        self.language
            .helper_line()
            .filter(|_| self.template.contains(HELPER_PLACEHOLDER))
    }

    fn body<'a>(&self, helper: impl Into<HookTarget<'a>>) -> String {
        let helper = helper.into();
        // A JSON string is a string literal of JavaScript and of Python,
        // whatever the path holds.
        let literal = serde_json::to_string(&helper.display().to_string())
            .expect("a string always serializes");
        // The constants go in first, so a placeholder's spelling inside the
        // helper's path is left as the path's. The global instruction guard's
        // prefilter is the guard's own (`crate::global_guard`), the same in
        // every script that asks the helper about a tool call, and a manifest
        // carries none of its placeholders.
        let mut guard = crate::global_guard::prefilter_constants(self.language);
        // The tools it asks about, from the guards that judge them.
        guard.push((
            "__HIDE_GUARDED__",
            crate::guardrails::payload::script_tools().to_string(),
        ));
        // What else it asks by, each from the guard that judges it.
        guard.extend([
            (
                "__HIDE_POLICY__",
                crate::guardrails::script_policy().to_string(),
            ),
            (
                "__HIDE_OPENERS__",
                crate::opener_guard::script_openers().to_string(),
            ),
            (
                "__HIDE_PANE_NAMES__",
                serde_json::json!(crate::pane::GIVEN_NAMES).to_string(),
            ),
            (
                "__HIDE_BUDGETS__",
                serde_json::to_value(BUDGETS)
                    .expect("numbers serialize")
                    .to_string(),
            ),
        ]);
        // The look carries placeholders of its own, so it goes in before them.
        let template = self
            .template
            .replacen("__HIDE_HELPER_CALL__", HELPER_CALL.trim_end(), 1)
            .replacen("__HIDE_GUARD_LOOK__", GUARD_LOOK.trim_end(), 1);
        let constants = self
            .constants
            .iter()
            .map(|(placeholder, value)| (*placeholder, *value))
            .chain(
                guard
                    .iter()
                    .map(|(placeholder, value)| (*placeholder, value.as_str())),
            );
        constants
            .fold(template, |body, (placeholder, value)| {
                body.replacen(placeholder, value, 1)
            })
            .replacen(
                "__HIDE_ROUTE__",
                &serde_json::to_string(&helper.arguments().split_whitespace().collect::<Vec<_>>())
                    .expect("strings serialize"),
                1,
            )
            .replacen(
                "__HIDE_NAME__",
                &named(self.own_folder.unwrap_or("hide"), helper.install()),
                1,
            )
            .replacen(HELPER_PLACEHOLDER, &literal, 1)
    }

    /// The version and hash a first line states, when it is this file's
    /// marker.
    fn marker<'a>(&self, line: &'a str) -> Option<(u32, &'a str)> {
        marker(self.language, self.source_name, line)
    }

    /// The helper path a body names.
    fn helper_of(&self, body: &str) -> Option<String> {
        let (before, after) = self.helper_line()?;
        let literal = body
            .lines()
            .find_map(|line| line.strip_prefix(before))?
            .strip_suffix(after)?;
        serde_json::from_str(literal).ok()
    }

    /// The exact bytes Hide writes for `helper`.
    pub fn text<'a>(&self, helper: impl Into<HookTarget<'a>>) -> String {
        let helper = helper.into();
        let body = self.body(helper);
        format!(
            "{}{}@{} sha256={}\n{body}",
            self.language.comment(),
            self.source_name,
            self.version,
            digest(&body)
        )
    }

    /// Judges the file against the one `helper` would be named in.
    fn observe<'a>(&self, at: AccountAt<'_>, helper: impl Into<HookTarget<'a>>) -> PluginObserved {
        let helper = helper.into();
        if !self.config_directory(at).is_dir() {
            return PluginObserved::ConfigAbsent;
        }
        let path = self.path(at, helper.install());
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return PluginObserved::Missing,
            Err(error) => {
                return PluginObserved::Unreadable(format!(
                    "{} could not be read: {error}",
                    path.display()
                ));
            }
        };
        let (first, body) = text.split_once('\n').unwrap_or((text.as_str(), ""));
        let Some((version, hash)) = self.marker(first) else {
            return PluginObserved::Foreign(self.name(helper.install()));
        };
        if !digest(body).eq_ignore_ascii_case(hash) {
            return PluginObserved::Edited;
        }
        if text == self.text(helper) {
            return PluginObserved::Current;
        }
        let what = self.noun;
        PluginObserved::Stale(match self.helper_of(body) {
            Some(found) if !Path::new(&found).exists() => {
                format!("the {what} points at {found}, which is gone")
            }
            _ if version != self.version => format!(
                "version {version} of the {what} is there; this build writes version {}",
                self.version
            ),
            Some(found) if Path::new(&found) != &*helper => format!(
                "the {what} runs {found}, not this build's {}",
                helper.display()
            ),
            _ => format!("the {what} is not this build's"),
        })
    }

    /// Why the file may not be written over what is there, if it may not.
    fn refusal(
        &self,
        at: AccountAt<'_>,
        observed: &PluginObserved,
        install: Option<&str>,
    ) -> Result<(), String> {
        match observed {
            PluginObserved::ConfigAbsent => Err(format!(
                "{} does not exist; the {} is put in once {} has made it",
                self.config_directory(at).display(),
                self.noun,
                self.agent
            )),
            PluginObserved::Foreign(_) => Err(format!(
                "{} is a file Hide did not write; Hide left it alone",
                self.path(at, install).display()
            )),
            PluginObserved::Unreadable(reason) => Err(reason.clone()),
            PluginObserved::Current
            | PluginObserved::Missing
            | PluginObserved::Stale(_)
            | PluginObserved::Edited => Ok(()),
        }
    }

    /// Writes this build's file. A file Hide did not write is never replaced,
    /// and the agent's own folder is never created. Writing the same bytes
    /// twice writes nothing; true when the file changed.
    fn install<'a>(
        &self,
        at: AccountAt<'_>,
        helper: impl Into<HookTarget<'a>>,
    ) -> Result<bool, String> {
        let helper = helper.into();
        let path = self.path(at, helper.install());
        let observed = self.observe(at, helper);
        self.refusal(at, &observed, helper.install())?;
        if observed == PluginObserved::Current {
            return Ok(false);
        }
        for folder in [
            self.scripts_directory(at),
            self.folder(at, helper.install()),
        ] {
            match std::fs::create_dir(&folder) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(format!("{} could not be made: {error}", folder.display()));
                }
            }
        }
        hide_platform::fs::atomic::write_file(
            &path,
            self.text(helper).as_bytes(),
            hide_platform::fs::Access::KeepOrPrivate,
        )
        .map(|_| true)
        .map_err(|error| format!("{} could not be written: {error}", path.display()))
    }

    fn owner(&self, at: AccountAt<'_>, install: Option<&str>) -> Result<Owner, String> {
        owner(&self.path(at, install), self.language, self.source_name)
    }

    /// Takes Hide's unedited file out; an edited one carries the operator's
    /// changes and stays, as does a file Hide did not write. True when a file
    /// went.
    fn remove(&self, at: AccountAt<'_>, install: Option<&str>) -> Result<bool, String> {
        remove_owned(&self.path(at, install), self.language, self.source_name)
    }
}

/// The version and hash a first line states, when it is the marker named
/// `source_name`.
fn marker<'a>(language: Language, source_name: &str, line: &'a str) -> Option<(u32, &'a str)> {
    let rest = line
        .strip_prefix(language.comment())?
        .strip_prefix(source_name)?;
    let (version, hash) = rest.strip_prefix('@')?.split_once(" sha256=")?;
    let valid = hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
    valid.then_some((version.parse().ok()?, hash))
}

/// Whose the file at `path`, marked `source_name` when it is Hide's, is.
fn owner(path: &Path, language: Language, source_name: &str) -> Result<Owner, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Owner::Absent),
        Err(error) => return Err(format!("{} could not be read: {error}", path.display())),
    };
    let (first, body) = text.split_once('\n').unwrap_or((text.as_str(), ""));
    Ok(match marker(language, source_name, first) {
        Some((_, hash)) if digest(body).eq_ignore_ascii_case(hash) => Owner::Hide,
        Some(_) => Owner::Edited,
        None => Owner::Other,
    })
}

/// Takes the file at `path` out when it is Hide's and unedited. True when it
/// went.
fn remove_owned(path: &Path, language: Language, source_name: &str) -> Result<bool, String> {
    if owner(path, language, source_name)? != Owner::Hide {
        return Ok(false);
    }
    remove_file(path).map(|()| true)
}

fn remove_file(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path)
        .map_err(|error| format!("{} could not be removed: {error}", path.display()))
}

/// The plugin an earlier build wrote for an agent under names no build writes
/// any more: the files it put in the agent's plugin folder, each by its name
/// and the marker that proves it Hide's. The plugin that replaces it takes it
/// out ([`Plugin::replaces`]), and so does the kit's one-time retirement of an
/// agent Hide does not offer, from the default account and from every profile
/// account it recorded (`hide_kit`'s `retired_agents`), by the rules every
/// plugin is taken out by: only an unedited file of Hide's goes, an edit keeps
/// every file, and Hide's own folder goes once empty.
#[derive(Debug)]
pub struct RetiredPlugin {
    /// The plugin folder in the default account, under its home.
    pub default_folder: &'static str,
    /// The plugin folder in a profile's account, under the account's folder.
    pub profile_folder: &'static str,
    pub files: &'static [RetiredFile],
}

/// One file of a [`RetiredPlugin`].
#[derive(Debug)]
pub struct RetiredFile {
    /// Hide's own folder inside the agent's that held it, if any.
    pub own_folder: Option<&'static str>,
    pub file_name: &'static str,
    /// The marker's name on the file's first line.
    pub source_name: &'static str,
}

/// What builds before 1.3.0 wrote for OpenCode: its 1.x file and the folder
/// its 2.x loaded, the server's and the terminal's halves
/// (`~/.config/opencode/plugins`, and `<account>/config/opencode/plugins` for a
/// profile, OpenCode's `XDG_CONFIG_HOME` being `<account>/config`).
pub const RETIRED_OPENCODE: RetiredPlugin = RetiredPlugin {
    default_folder: ".config/opencode/plugins",
    profile_folder: "config/opencode/plugins",
    files: &[
        RetiredFile {
            own_folder: None,
            file_name: "hide.js",
            source_name: "hide-opencode-plugin",
        },
        RetiredFile {
            own_folder: Some("hide-opencode"),
            file_name: "server.js",
            source_name: "hide-opencode-server",
        },
        RetiredFile {
            own_folder: Some("hide-opencode"),
            file_name: "tui.js",
            source_name: "hide-opencode-tui",
        },
    ],
};

impl RetiredFile {
    fn path(&self, folder: &Path, install: Option<&str>) -> PathBuf {
        match self.own_folder {
            Some(own) => folder.join(named(own, install)).join(self.file_name),
            None => folder.join(named(self.file_name, install)),
        }
    }

    fn owner(&self, folder: &Path, install: Option<&str>) -> Result<Owner, String> {
        owner(
            &self.path(folder, install),
            Language::JavaScript,
            self.source_name,
        )
    }
}

impl RetiredPlugin {
    /// The plugin folder of the default account under `home`.
    pub fn default_folder(&self, home: &Path) -> PathBuf {
        home.join(self.default_folder)
    }

    /// The plugin folder of the profile account whose folder is `account`.
    pub fn profile_folder(&self, account: &Path) -> PathBuf {
        account.join(self.profile_folder)
    }

    /// Takes the installation `install`'s unedited files out of the plugin
    /// folder `folder`, unless one of them is edited, which makes the plugin
    /// the operator's, and Hide's own folder once nothing is left in it.
    /// Absent files and a folder that is gone are nothing to do. True when a
    /// file went.
    pub fn remove(&self, folder: &Path, install: Option<&str>) -> Result<bool, String> {
        if self.owner(folder, install)? == Owner::Edited {
            return Ok(false);
        }
        self.take_out(folder, install, &[Owner::Hide])
    }

    /// Whose the plugin is: the operator's once any file of it is edited.
    fn owner(&self, folder: &Path, install: Option<&str>) -> Result<Owner, String> {
        let owners = self
            .files
            .iter()
            .map(|file| file.owner(folder, install))
            .collect::<Result<Vec<_>, _>>()?;
        Ok([Owner::Edited, Owner::Hide, Owner::Other]
            .into_iter()
            .find(|owner| owners.contains(owner))
            .unwrap_or(Owner::Absent))
    }

    /// Removes each file that is one of `whose`, and Hide's own folder once
    /// nothing is left in it. True when a file went.
    fn take_out(
        &self,
        folder: &Path,
        install: Option<&str>,
        whose: &[Owner],
    ) -> Result<bool, String> {
        let mut removed = false;
        for file in self.files {
            if whose.contains(&file.owner(folder, install)?) {
                remove_file(&file.path(folder, install))?;
                removed = true;
            }
        }
        for own in self.files.iter().filter_map(|file| file.own_folder) {
            remove_if_empty(&folder.join(named(own, install)))?;
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests;
