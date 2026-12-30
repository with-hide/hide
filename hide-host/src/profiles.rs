//! The machine's agent profiles, which the node that runs on it owns (PRD
//! agent-profiles D-04, D-20, D-24, D-29, D-30; docs/ARCHITECTURE.md, The
//! node's profile file).
//!
//! One file in the node's state folder (`hide_kit::layout::agent_profiles`)
//! holds every profile of the machine and each agent's default one, and only
//! this module reads or writes it, one read or change at a time, replacing it
//! whole. The kit reads it through [`source`] once a pass holds the account's
//! lock, so a pass installs and takes out by the file as it is then; this
//! module never holds the file while it waits on the kit, and every change is
//! followed by a pass of its own.
//! A change names the file's version it was made against, so two screens
//! editing at once never overwrite each other. Adding a profile checks it
//! (`hide_agent_adapter::resolve`), makes its account's folder private when
//! it is missing and checks that it is the account's own
//! (`hide_kit::prepare_account`), before anything is saved; the kit then
//! installs into it. Removing one marks it as being removed, and it leaves
//! the file once the kit has taken Hide's pieces out of its account, here or
//! in a later kit pass.
//!
//! A copy of a built-in agent that the machine's agent definition folder
//! gives a folder of its own (`Definition::profile`) runs as one profile
//! more, by an id that names the copy (`ProfileId::of_copy`). It is never
//! written here: every answer about it is made from its definition file as
//! that file is then ([`copies`]), so nothing kept can fall behind the file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hide_agent_adapter::account::Refusal;
use hide_agent_adapter::definition::{By, Catalog, Definition, builtins};
use hide_agent_adapter::{Account, AccountKey, AccountRef, NodeEnv, Profile, ProfileId};
use hide_kit::{KitProfiles, ProfilePlace, ProfileReport, ProfileSource};
use serde::{Deserialize, Serialize};

use crate::error::{ErrorCode, HostError, HostResult};
use crate::serve::Env;
use hide_node_link::profiles::{
    AccountWho, ListedProfile, MAX_PROFILES, ProfileApplied, ProfileField, ProfileLaunch,
    ProfileList, ProfileLogin, ProfileOp, ProfileProgram, ProfileReason, ProfileRefusal,
    ProfileStart,
};

const FORMAT: u32 = 1;
/// The largest profile file read or written: 64 profiles of ordinary
/// variables are a few KiB, and a start could not carry much more on any
/// system (Windows' whole environment block is 32 K characters).
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_NAME_BYTES: usize = 64;
const MAX_PROGRAM_BYTES: usize = 4096;

/// One read or change of the file at a time per process; the node is the
/// file's only writer. Never held while the kit runs: a pass takes it inside
/// the account's lock to read the file ([`source`]).
static FILE: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct File {
    format: u32,
    version: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    profiles: Vec<Stored>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    defaults: BTreeMap<String, ProfileId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Stored {
    #[serde(flatten)]
    profile: Profile,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    removing: bool,
    /// Its account shares the default one's rules, skills and commands
    /// (`crate::shared_setup`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    shares: bool,
    /// Links of that sharing may be in its account: raised before the first is
    /// made, and lowered once the last is out, so a node that ends or fails
    /// between takes them out later.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    linked: bool,
}

impl Stored {
    fn sharing(&self) -> bool {
        self.shares && !self.removing
    }
}

/// Where this node keeps the file, and the home its accounts are under.
struct Place {
    file: PathBuf,
    home: PathBuf,
}

fn place(env: &Env) -> HostResult<Place> {
    match (&env.state, &env.home) {
        (Some(state), Some(home)) => Ok(Place {
            file: hide_kit::layout::agent_profiles(state),
            home: home.clone(),
        }),
        _ => Err(HostError::new(
            ErrorCode::Unsupported,
            "This node has no home or state folder, so it keeps no agent profiles",
        )),
    }
}

fn load(path: &Path) -> HostResult<File> {
    use std::io::Read;
    let unread = |error: std::io::Error| {
        HostError::new(
            ErrorCode::Io,
            format!("{} could not be read: {error}", path.display()),
        )
    };
    let opened = match std::fs::File::open(path) {
        Ok(opened) => opened,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(File {
                format: FORMAT,
                ..File::default()
            });
        }
        Err(error) => return Err(unread(error)),
    };
    // Read no more than the cap, whatever the file's length says: it may
    // grow between the look and the read.
    let mut bytes = Vec::new();
    opened
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(HostError::new(
            ErrorCode::TooLarge,
            format!(
                "{} is larger than {MAX_FILE_BYTES} bytes, so it was not read",
                path.display()
            ),
        ));
    }
    let file: File = serde_json::from_slice(&bytes).map_err(|error| {
        HostError::new(
            ErrorCode::Io,
            format!("{} is damaged: {error}", path.display()),
        )
    })?;
    if file.format > FORMAT {
        return Err(HostError::new(
            ErrorCode::Unsupported,
            format!("{} was written by a newer Hide", path.display()),
        ));
    }
    Ok(file)
}

fn save(path: &Path, file: &File) -> HostResult<()> {
    let mut bytes = serde_json::to_vec_pretty(file).map_err(|error| {
        HostError::new(
            ErrorCode::Io,
            format!("The profiles could not be encoded: {error}"),
        )
    })?;
    bytes.push(b'\n');
    if bytes.len() > MAX_FILE_BYTES {
        return Err(HostError::new(
            ErrorCode::TooLarge,
            format!("The profiles would be larger than {MAX_FILE_BYTES} bytes"),
        ));
    }
    hide_platform::fs::atomic::write_file(path, &bytes, hide_platform::fs::Access::Private)
        .map(drop)
        .map_err(|error| {
            HostError::new(
                ErrorCode::Io,
                format!("{} could not be written: {error}", path.display()),
            )
        })
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    FILE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The machine's profiles, each with its pieces as the kit judges them.
pub fn list(env: &Env, values: bool) -> HostResult<ProfileList> {
    let place = place(env)?;
    let judged = judge(env, None);
    let file = read(&place.file)?;
    Ok(listed(&place.home, &file, judged, values))
}

/// Notes that the folders the profiles of `file` run in are theirs.
fn name_accounts(home: &Path, file: &File) {
    for Stored { profile, .. } in &file.profiles {
        let adapter = hide_agent_adapter::adapter(&profile.kind);
        let account = adapter.and_then(|adapter| resolved(adapter, home, profile).ok());
        if let Some(account) = account.filter(|account| !account.key.is_default()) {
            crate::account_sign_in::named(&account);
        }
    }
}

/// Links what the accounts that share do, or the one of the profile `only`
/// alone. The file is held meanwhile, so no change of it comes between.
fn share(place: &Place, only: Option<&ProfileId>) {
    let _file = lock();
    let Ok(file) = load(&place.file) else { return };
    for stored in &file.profiles {
        if stored.sharing() && only.is_none_or(|id| *id == stored.profile.id) {
            crate::shared_setup::settle(&place.home, &stored.profile, true);
        }
    }
}

/// Takes the links out of the accounts that share no more. A profile whose
/// links could not all go stays marked, and the next change or start tries
/// again.
fn unshare(place: &Place) {
    let _file = lock();
    let Ok(mut file) = load(&place.file) else {
        return;
    };
    let at = |profile: &Profile| {
        let adapter = hide_agent_adapter::adapter(&profile.kind)?;
        let account = resolved(adapter, &place.home, profile).ok()?;
        Some((profile.kind.clone(), account.key))
    };
    // Another profile of the same account may share still.
    let kept: Vec<_> = file
        .profiles
        .iter()
        .filter(|stored| stored.sharing())
        .filter_map(|stored| at(&stored.profile))
        .collect();
    let mut moved = false;
    for stored in &mut file.profiles {
        if stored.linked && !stored.sharing() {
            let out = at(&stored.profile).is_some_and(|account| kept.contains(&account))
                || crate::shared_setup::settle(&place.home, &stored.profile, false);
            stored.linked = !out;
            moved |= out;
        }
    }
    // Nothing a list says moved, so its version stands.
    if moved && let Err(error) = save(&place.file, &file) {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "profiles", "kind": "account_share.unsaved", "reason": format!("{:?}", error.code),
        }));
    }
}

/// The accounts of `adapter`'s agent on this machine: its default one, then
/// each profile's, one being removed included.
pub(crate) fn accounts(
    env: &Env,
    adapter: &hide_agent_adapter::AgentAdapter,
) -> HostResult<Vec<crate::account_sign_in::Known>> {
    let place = place(env)?;
    let builtin = Profile::builtin_default(adapter.id);
    let stored = read(&place.file)?.profiles;
    Ok(std::iter::once(builtin)
        .chain(stored.into_iter().map(|stored| stored.profile))
        .filter(|profile| profile.kind == adapter.id)
        .filter_map(|profile| {
            let account = resolved(adapter, &place.home, &profile).ok()?;
            Some((profile.id, account))
        })
        .collect())
}

/// Applies `op` to the profiles of the version `expected_version`, then
/// installs or takes out the pieces of the accounts it touches.
pub fn apply(env: &Env, op: ProfileOp, expected_version: u64) -> HostResult<ProfileApplied> {
    let place = place(env)?;
    let changed = {
        let _file = lock();
        let file = load(&place.file)?;
        if file.version != expected_version {
            return Err(HostError::new(
                ErrorCode::Conflict,
                "The profiles changed since they were read; read them again",
            ));
        }
        match change(&place.home, &file, op) {
            Ok(changed) => {
                save(&place.file, &changed.file)?;
                // The ones before the change too: a node that ended right
                // after an earlier save left its mark, and one this change
                // removes keeps its folder.
                name_accounts(&place.home, &file);
                name_accounts(&place.home, &changed.file);
                Ok(changed)
            }
            Err(refused) => Err((refused, file)),
        }
    };
    let changed = match changed {
        Ok(changed) => changed,
        Err((refused, file)) => {
            return Ok(ProfileApplied {
                refused: Some(refused),
                added: None,
                list: listed(&place.home, &file, judge(env, None), false),
            });
        }
    };
    // Before the kit's pass, after which a removed profile is forgotten.
    unshare(&place);
    let judged = judge(env, changed.install.then(BTreeSet::new));
    let file = settle(&place.file, &judged)?;
    // After the kit's pass, so that what Hide keeps in every account is there
    // first.
    share(&place, None);
    Ok(ProfileApplied {
        refused: None,
        added: changed.added,
        list: listed(&place.home, &file, judged, false),
    })
}

/// Reinstall of the pieces of the profile `id`, even those the operator
/// took out of its account.
pub fn install(env: &Env, id: ProfileId) -> HostResult<ProfileList> {
    let place = place(env)?;
    let file = read_for(&place, &id)?;
    if !file
        .profiles
        .iter()
        .any(|stored| stored.profile.id == id && !stored.removing)
    {
        return Err(HostError::new(
            ErrorCode::NotFound,
            format!("This machine has no profile {}", id.0),
        ));
    }
    let judged = judge(env, Some(BTreeSet::from([id])));
    let file = settle(&place.file, &judged)?;
    Ok(listed(&place.home, &file, judged, false))
}

/// How a start of `kind` with the profile `id` runs on this machine (PRD
/// agent-profiles D-26, D-27, B22): the profile as the file holds it now,
/// resolved as it was checked when it was added, its program found, and the
/// `hide` beside this node, which the start line runs. A profile that is
/// gone says so, so its caller can name it and say how to start with
/// another; one being removed, another agent's, whose program is not here,
/// or that this node cannot start is refused with a reason that names it.
/// Only a node that keeps no profiles, or a file it cannot read, fails.
pub fn launch(env: &Env, kind: &str, id: &ProfileId) -> HostResult<ProfileLaunch> {
    launch_beside(env, kind, id, env.program.as_deref())
}

/// A profile as a start of it runs on this machine now: the profile as the
/// file holds it, its account resolved, and its program found.
struct Runnable {
    profile: Profile,
    account: hide_agent_adapter::Account,
    program: Option<ProfileProgram>,
}

/// The profile `id` of `kind` as a start of it would run here now, or what
/// a start is answered instead: gone, or refused with a sentence that names
/// it. The one check a pane's start and Hide AI's backend of the profile
/// make, so the two run it alike.
fn runnable(env: &Env, kind: &str, id: &ProfileId) -> HostResult<Result<Runnable, ProfileLaunch>> {
    let place = place(env)?;
    let file = read_for(&place, id)?;
    let refused = |text: String| Ok(Err(ProfileLaunch::Refused { text }));
    let (profile, account) = match account_of(&place.home, &file, id, kind) {
        Ok(found) => found,
        Err(Unusable::Gone) => return Ok(Err(ProfileLaunch::Gone)),
        Err(Unusable::Removing(profile)) => {
            return refused(format!("the profile {} is being removed", profile.name));
        }
        Err(Unusable::OtherAgent(profile)) => {
            return refused(format!(
                "the profile {} is not one of {kind}'s",
                profile.name
            ));
        }
        Err(Unusable::Unresolved(profile, refusal)) => {
            return refused(format!(
                "the profile {} cannot start here: {refusal}",
                profile.name
            ));
        }
    };
    let program = match account_program(kind, profile.program.as_deref(), &account) {
        Ok(program) => program,
        Err(why) => {
            return refused(format!(
                "the profile {} cannot start its program: {why}",
                profile.name
            ));
        }
    };
    if file.profiles.iter().any(|stored| stored.linked) {
        unshare(&place);
        // What the operator added to the default account since the last start.
        share(&place, Some(id));
    }
    Ok(Ok(Runnable {
        profile: profile.clone(),
        account,
        program,
    }))
}

/// How Hide AI runs the agent `kind` as the profile `id` on this machine
/// (PRD agent-profiles-phase2 D-09): the variables and the program a start
/// of the profile runs with, for the backend the core asks for that item
/// (`ai::BackendSpec::profile`). The built-in default runs as the agent
/// always has. A profile that is gone, being removed, another agent's, or
/// that cannot start here is refused with the sentence a start would get.
pub fn ai_run(env: &Env, kind: &str, id: &ProfileId) -> HostResult<hide_ai::ItemRun> {
    if id.is_default() {
        return Ok(hide_ai::ItemRun::default());
    }
    match runnable(env, kind, id)? {
        Ok(Runnable {
            account, program, ..
        }) => Ok(item_run(account, program)),
        Err(ProfileLaunch::Refused { text }) => Err(HostError::new(ErrorCode::InvalidPath, text)),
        Err(_) => Err(HostError::new(
            ErrorCode::NotFound,
            format!("This machine has no profile {}", id.0),
        )),
    }
}

/// [`launch`] by the node whose program is `own`. The built-in default runs as
/// the agent always has, with nothing of a profile's: it is asked for the
/// `hide` that hands over what one start alone carries.
fn launch_beside(
    env: &Env,
    kind: &str,
    id: &ProfileId,
    own: Option<&Path>,
) -> HostResult<ProfileLaunch> {
    let (profile, account, program) = if id.is_default() {
        (
            Profile::builtin_default(kind),
            (AccountKey::Default, Vec::new()),
            None,
        )
    } else {
        match runnable(env, kind, id)? {
            Ok(Runnable {
                profile,
                account,
                program,
            }) => (profile, (account.key, account.env), program),
            Err(answer) => return Ok(answer),
        }
    };
    let (account, env) = account;
    let refused = |text: String| Ok(ProfileLaunch::Refused { text });
    let exec = match own
        .ok_or_else(|| "its node's program is unknown".to_owned())
        .and_then(exec_command)
    {
        Ok(exec) => exec,
        Err(why) => {
            return refused(format!(
                "this machine cannot start the profile {}: {why}",
                profile.name
            ));
        }
    };
    Ok(ProfileLaunch::Ready(ProfileStart {
        name: profile.name.clone(),
        account,
        version: profile.version,
        env,
        program,
        exec,
    }))
}

/// The account a start of `kind` with the profile `id` runs in, for the
/// node to write the agent's folder trust there (docs/agent-hooks.md,
/// Profile accounts): `None` for a profile in the agent's default account,
/// whose trust is the default's. A profile that is gone, another agent's,
/// being removed, or whose account Hide may not write in
/// (`hide_kit::trust_writable`) is refused with a reason that names it.
pub fn trust_account(
    env: &Env,
    kind: &str,
    id: &ProfileId,
) -> HostResult<Option<hide_agent_adapter::Account>> {
    let refused = |text: String| Err(HostError::new(ErrorCode::InvalidPath, text));
    if id.is_default() {
        return Ok(None);
    }
    let place = place(env)?;
    let file = read_for(&place, id)?;
    let (profile, account) = match account_of(&place.home, &file, id, kind) {
        Ok(found) => found,
        Err(Unusable::Gone) => {
            return refused(format!("the profile {} is no longer on this machine", id.0));
        }
        Err(Unusable::Removing(profile)) => {
            return refused(format!("the profile {} is being removed", profile.name));
        }
        Err(Unusable::OtherAgent(profile)) => {
            return refused(format!(
                "the profile {} is not one of {kind}'s",
                profile.name
            ));
        }
        Err(Unusable::Unresolved(profile, refusal)) => {
            return refused(format!(
                "the profile {} cannot start here: {refusal}",
                profile.name
            ));
        }
    };
    if profile.account.is_none() {
        return Ok(None);
    }
    hide_kit::trust_writable(&place.home, profile).map_err(|why| {
        HostError::new(
            ErrorCode::InvalidPath,
            format!(
                "Hide may not write in the profile {}'s account: {why}",
                profile.name
            ),
        )
    })?;
    Ok(Some(account))
}

/// Why the profile a call names cannot be used now ([`account_of`]).
enum Unusable<'f> {
    /// The file holds no such profile (or names the built-in one).
    Gone,
    Removing(&'f Profile),
    /// Another agent's.
    OtherAgent(&'f Profile),
    /// It does not resolve on this node.
    Unresolved(&'f Profile, Refusal),
}

/// The profile `id` of the `kind` agent as `file` holds it, with the account
/// it runs in on this node, resolved as when it was added: the one lookup a
/// start, a trust write and a usage read make of a profile, each wording
/// why not in its own terms.
fn account_of<'f>(
    home: &Path,
    file: &'f File,
    id: &ProfileId,
    kind: &str,
) -> Result<(&'f Profile, hide_agent_adapter::Account), Unusable<'f>> {
    let stored = file
        .profiles
        .iter()
        .find(|stored| stored.profile.id == *id && !id.is_default())
        .ok_or(Unusable::Gone)?;
    let profile = &stored.profile;
    if stored.removing {
        return Err(Unusable::Removing(profile));
    }
    let adapter = hide_agent_adapter::adapter(kind)
        .filter(|adapter| adapter.id == profile.kind)
        .ok_or(Unusable::OtherAgent(profile))?;
    let account = resolved(adapter, home, profile)
        .map_err(|refusal| Unusable::Unresolved(profile, refusal))?;
    Ok((profile, account))
}

/// The account `profile` runs in on the node whose home is `home`.
fn resolved(
    adapter: &hide_agent_adapter::AgentAdapter,
    home: &Path,
    profile: &Profile,
) -> Result<hide_agent_adapter::Account, Refusal> {
    adapter.resolve(profile, &NodeEnv::new(Some(home.to_path_buf())))
}

/// What a run of `kind` in `account` starts instead of the agent's own
/// program: the profile's `program`, and the words of an account no variable
/// moves, before any other. `None` runs the agent as it always has.
pub(crate) fn account_program(
    kind: &str,
    program: Option<&str>,
    account: &Account,
) -> Result<Option<ProfileProgram>, String> {
    let own = hide_agent_adapter::adapter(kind)
        .filter(|_| !account.arguments.is_empty())
        .map(|adapter| adapter.executables[0]);
    let Some(program) = program.or(own) else {
        return Ok(None);
    };
    let mut found = program_start(program)?;
    found.leading.extend(account.arguments.iter().cloned());
    Ok(Some(found))
}

/// The run of Hide AI's backend that `account` and its `program` make.
pub(crate) fn item_run(account: Account, program: Option<ProfileProgram>) -> hide_ai::ItemRun {
    hide_ai::ItemRun {
        env: account.env,
        program: program.map(|program| hide_ai::Wrapper {
            file: PathBuf::from(program.file),
            leading: program.leading,
        }),
    }
}

/// How the profile's `program` starts here: a bare name found as a pane's
/// shell finds an agent's program (`hide_platform::programs::account_path`),
/// or an absolute path, each a program this account can start
/// (`hide_platform::programs::runnable`) and read as it starts
/// (`hide_platform::programs::Start`). Why it cannot start otherwise.
pub(crate) fn program_start(program: &str) -> Result<ProfileProgram, String> {
    use hide_platform::programs::{Program, Start, account_path, runnable};
    let search = account_path().ok_or("this account's PATH cannot be read")?;
    let named = Path::new(program);
    let found = if named.components().count() > 1 {
        if !named.is_absolute() {
            return Err(format!("{program} is not an absolute path"));
        }
        Program::at(named, search)?
    } else {
        let found = Program::find(&search, program)
            .ok_or_else(|| format!("{program} is not a program this machine finds"))?;
        runnable(found.path(), Some(found.search()))?;
        found
    };
    let (file, leading) = match found.start() {
        Start::Direct { program, leading } => (program, leading),
        Start::Batch => (found.into_path(), Vec::new()),
    };
    let text = |word: std::ffi::OsString| {
        word.into_string()
            .map_err(|_| format!("{program} starts with a path that is not text"))
    };
    Ok(ProfileProgram {
        file: text(file.into_os_string())?,
        leading: leading.into_iter().map(text).collect::<Result<_, _>>()?,
    })
}

/// The `hide` beside the node's own program `own`, which runs a profile's
/// start (`hide agent exec`): the node and it come from one build.
pub(crate) fn exec_command(own: &Path) -> Result<String, String> {
    let exec = own.with_file_name(format!("hide{}", std::env::consts::EXE_SUFFIX));
    hide_platform::programs::runnable(&exec, None)?;
    exec.into_os_string()
        .into_string()
        .map_err(|_| "its hide command's path is not text".to_owned())
}

/// Where a kit pass of this node reads the profiles
/// (`hide_kit::KitTarget::profiles`): the file, read when the pass holds
/// the account's lock. A node that keeps none has no source, and a file that
/// cannot be read leaves every profile account as it is; the kit logs why.
pub(crate) fn source(env: &Env) -> Option<ProfileSource> {
    let place = place(env).ok()?;
    Some(ProfileSource::new(move || {
        let mut profiles = kit_profiles(&read(&place.file).map_err(|error| error.message)?);
        // A folder that cannot be read says nothing of its copies, so the
        // pass leaves their accounts as they are, and only theirs.
        match copies_read(&place.home) {
            Some(copies) => profiles.live.extend(copies),
            None => profiles.copies_unread = true,
        }
        Ok(profiles)
    }))
}

/// Drops the profiles being removed whose accounts a kit pass found free of
/// Hide's pieces.
pub(crate) fn settle_after_kit(env: &Env, reports: &[ProfileReport]) {
    let Ok(place) = place(env) else {
        return;
    };
    // One the node ended in the middle of keeps its profile until its links
    // are out.
    unshare(&place);
    let judged = Judged {
        reports: Some(reports.to_vec()),
        unjudged: None,
    };
    if let Err(error) = settle(&place.file, &judged) {
        log("profiles.settle_failed", &error.message);
    }
}

/// The accounts this node reads sessions in (PRD agent-profiles D-36,
/// `hide_session::Accounts`): each agent's default account under `home`, and
/// the account of every profile the file holds, one being removed included,
/// whose sessions stay readable until it leaves the file. A node that keeps
/// no profiles, or whose file cannot be read, reads the default accounts
/// alone, and the log says why; one whose file cannot be read never answers
/// that the default account is all it keeps
/// (`hide_session::Accounts::default_alone`), nor does one that could not be
/// looked at. The answer is kept while a look at the file and at the definition
/// files finds what it found (`hide_session::stamp::Seen`), so a session read
/// costs one stat of each.
pub fn session_accounts(state: Option<&Path>, home: &Path) -> Arc<hide_session::Accounts> {
    machine(state, home).0
}

/// [`session_accounts`], and the agents this machine knows a program as: the
/// built-in ones and the copies of the definition folder, the built-in ones
/// alone where that cannot be read.
pub(crate) fn machine(
    state: Option<&Path>,
    home: &Path,
) -> (Arc<hide_session::Accounts>, Arc<[Definition]>) {
    static KEPT: Mutex<Option<KeptAccounts>> = Mutex::new(None);
    use hide_session::stamp::Seen;
    let file = state.map(hide_kit::layout::agent_profiles);
    let seen = file
        .as_deref()
        .map_or(Seen::Absent, hide_session::stamp::seen_at);
    let definitions = definitions_seen(home);
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(kept) = kept.as_ref().filter(|kept| {
        kept.home == home
            && kept.file == file
            && kept.seen == seen
            && kept.definitions == definitions
    }) {
        return (Arc::clone(&kept.accounts), Arc::clone(&kept.agents));
    }
    let agents = catalog(home)
        .inspect_err(|error| log("profiles.definitions_unread", &error.message))
        .map_or_else(|_| builtins().to_vec(), |catalog| catalog.definitions);
    // A file that could not be looked at is not read: what it keeps is not
    // known, never the default accounts alone a missing file reads as.
    let profiles = match &seen {
        Seen::Unseen(kind) => Err(HostError::new(
            ErrorCode::Io,
            format!("the profile file could not be looked at: {kind}"),
        )),
        Seen::At(_) | Seen::Absent => file.as_deref().map(read).transpose(),
    };
    let accounts = match profiles {
        Ok(read) => {
            let mut profiles: Vec<_> = read.map_or_else(Vec::new, |read| {
                read.profiles
                    .into_iter()
                    .map(|stored| stored.profile)
                    .collect()
            });
            profiles.extend(profiles_of(&agents, home));
            hide_session::Accounts::new(home).with_profiles(&profiles)
        }
        Err(error) => {
            log("profiles.session_accounts_unread", &error.message);
            hide_session::Accounts::new(home).unread()
        }
    };
    let accounts = Arc::new(accounts);
    let agents: Arc<[Definition]> = agents.into();
    *kept = Some(KeptAccounts {
        home: home.to_path_buf(),
        file,
        seen,
        definitions,
        accounts: Arc::clone(&accounts),
        agents: Arc::clone(&agents),
    });
    (accounts, agents)
}

/// [`machine`]'s last answer and what it was made from.
struct KeptAccounts {
    home: PathBuf,
    file: Option<PathBuf>,
    seen: hide_session::stamp::Seen,
    definitions: Vec<(PathBuf, hide_session::stamp::Seen)>,
    accounts: Arc<hide_session::Accounts>,
    agents: Arc<[Definition]>,
}

/// Each definition file of `home`'s folder as a look at it finds it, the
/// folder itself where it cannot be listed: what [`copies`] is made from.
fn definitions_seen(home: &Path) -> Vec<(PathBuf, hide_session::stamp::Seen)> {
    hide_kit::agent_definitions::files_read(home)
        .unwrap_or_else(|_| vec![hide_kit::layout::agent_definitions(home)])
        .into_iter()
        .map(|path| {
            let seen = hide_session::stamp::seen_at(&path);
            (path, seen)
        })
        .collect()
}

/// The file as it is now.
fn read(path: &Path) -> HostResult<File> {
    let _file = lock();
    load(path)
}

/// The file with the machine's copies' profiles beside its own when `id` is
/// a copy's, for a call that names one profile.
fn read_for(place: &Place, id: &ProfileId) -> HostResult<File> {
    let mut file = read(&place.file)?;
    if id.copy().is_some() {
        file.profiles
            .extend(copies(&place.home)?.into_iter().map(|profile| Stored {
                profile,
                removing: false,
                shares: false,
                linked: false,
            }));
    }
    Ok(file)
}

/// The profile of each copy of a built-in agent that the definition folder of
/// the account at `home` gives a folder of its own, made from the files as
/// they are now. Its `version` names what the profile says, so a start whose
/// file was edited while it was starting is told apart as any profile's is.
fn copies(home: &Path) -> HostResult<Vec<Profile>> {
    catalog(home).map(|catalog| profiles_of(&catalog.definitions, home))
}

/// The built-in agents and the ones of the definition folder at `home`.
fn catalog(home: &Path) -> HostResult<Catalog> {
    hide_kit::agent_definitions::definitions(home).map_err(|reason| {
        HostError::new(
            ErrorCode::Io,
            format!("the agent definition folder could not be read: {reason}"),
        )
    })
}

/// The profile of each copy among `definitions` ([`copies`]).
fn profiles_of(definitions: &[Definition], home: &Path) -> Vec<Profile> {
    use sha2::{Digest, Sha256};
    definitions
        .iter()
        .filter_map(|definition| definition.profile(home))
        .map(|profile| {
            let said = format!(
                "{:?}",
                (
                    &profile.kind,
                    &profile.name,
                    &profile.account,
                    &profile.program
                )
            );
            let digest = Sha256::digest(said.as_bytes());
            // Four bytes, so every reader of a version, JavaScript's numbers
            // among them, holds it whole.
            let version = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
            Profile {
                version: u64::from(version),
                ..profile
            }
        })
        .collect()
}

/// [`copies`] for an answer about every profile of the machine: a folder
/// that cannot be read leaves out its copies alone, `None`, and the log says
/// why. A call that names one copy is told instead ([`read_for`]).
fn copies_read(home: &Path) -> Option<Vec<Profile>> {
    copies(home)
        .inspect_err(|error| log("profiles.definitions_unread", &error.message))
        .ok()
}

/// What the kit found for the profiles.
struct Judged {
    reports: Option<Vec<ProfileReport>>,
    unjudged: Option<String>,
}

/// The kit's judgment of every profile in the file as the kit reads it: a
/// pass when `reinstall` is given, with those profiles' pieces put back, a
/// read otherwise.
fn judge(env: &Env, reinstall: Option<BTreeSet<ProfileId>>) -> Judged {
    let mut target = match crate::kit::profile_target(env) {
        Ok(target) => target,
        Err(error) => {
            return Judged {
                reports: None,
                unjudged: Some(error.message),
            };
        }
    };
    target.profiles = source(env);
    let answer = match reinstall {
        Some(reinstall) => hide_kit::apply_profiles(&target, &reinstall).map(|applied| {
            if let Some(unsaved) = &applied.unsaved {
                log("profiles.record_unsaved", unsaved);
            }
            applied.profiles
        }),
        None => hide_kit::profile_status(&target),
    };
    match answer {
        Ok(reports) => Judged {
            reports: Some(reports),
            unjudged: None,
        },
        Err(refusal) => Judged {
            reports: None,
            unjudged: Some(refusal.detail),
        },
    }
}

/// Forgets the profiles being removed that the kit reported free to go, and
/// answers the file as it is then.
fn settle(path: &Path, judged: &Judged) -> HostResult<File> {
    let _file = lock();
    let mut file = load(path)?;
    let Some(reports) = &judged.reports else {
        return Ok(file);
    };
    let free: BTreeSet<(&ProfileId, u64)> = reports
        .iter()
        .filter(|report| matches!(report.place, ProfilePlace::Removing { failure: None }))
        .map(|report| (&report.id, report.version))
        .collect();
    let before = file.profiles.len();
    file.profiles.retain(|stored| {
        !(stored.removing
            && !stored.linked
            && free.contains(&(&stored.profile.id, stored.profile.version)))
    });
    if file.profiles.len() != before {
        file.version += 1;
        save(path, &file)?;
    }
    Ok(file)
}

fn kit_profiles(file: &File) -> KitProfiles {
    let (going, live): (Vec<&Stored>, Vec<&Stored>) =
        file.profiles.iter().partition(|stored| stored.removing);
    KitProfiles {
        live: live
            .into_iter()
            .map(|stored| stored.profile.clone())
            .collect(),
        going: going
            .into_iter()
            .map(|stored| stored.profile.clone())
            .collect(),
        copies_unread: false,
        sharing: file
            .profiles
            .iter()
            .filter(|stored| stored.linked)
            .map(|stored| stored.profile.id.clone())
            .collect(),
    }
}

/// What a list says of a profile's account beside its pieces: the account
/// this node resolves it in, keyed as `resolve` keys it (D-12, D-15), which
/// the core compares accounts by; whether it is signed in (`crate::login`),
/// for a profile in an account of its own that runs the agent's own program
/// (a program of its own signs in its own way, D-16); and the account
/// variables a start of it sets, exactly as it sets them and a hook reports
/// them, by which the core knows a pane the operator started by hand
/// (D-03). A profile this node cannot resolve has none of them: its add was
/// refused for that reason already, and no start can take it.
fn account_facts(home: &Path, stored: &Stored) -> AccountFacts {
    let profile = &stored.profile;
    let Some(adapter) = hide_agent_adapter::adapter(&profile.kind) else {
        return AccountFacts::default();
    };
    let Ok(account) = resolved(adapter, home, profile) else {
        return AccountFacts::default();
    };
    if stored.removing || profile.account.is_none() {
        return AccountFacts {
            key: Some(account.key),
            ..AccountFacts::default()
        };
    }
    let variables = adapter
        .account_rule()
        .into_iter()
        .flat_map(|rule| &rule.vars)
        .filter_map(|var| {
            account
                .env
                .iter()
                .find(|(name, _)| *name == var.name)
                .map(|(name, value)| (name.clone(), value.clone()))
        })
        .collect();
    let login = profile
        .program
        .is_none()
        .then(|| crate::login::login(&profile.kind, &account))
        .flatten();
    AccountFacts {
        words: !account.arguments.is_empty(),
        key: Some(account.key),
        login,
        variables,
    }
}

/// [`account_facts`]' answer.
#[derive(Default)]
struct AccountFacts {
    key: Option<hide_agent_adapter::AccountKey>,
    login: Option<hide_node_link::profiles::ProfileLogin>,
    variables: Vec<(String, String)>,
    /// Its program starts with words of the account's own.
    words: bool,
}

/// The account of the profile `id` that a usage read of `source` reads
/// (PRD agent-profiles B23): one of this node's profiles, of the agent the
/// source is, in an account of its own. The core names the profile and
/// never its folder, so a read stays inside an account this node keeps.
pub fn usage_account(
    env: &Env,
    source: hide_node_link::usage::LimitSource,
    id: &ProfileId,
) -> HostResult<hide_agent_adapter::Account> {
    let refused = |text: String| HostError::new(ErrorCode::InvalidPath, text);
    let kind = hide_agent_adapter::ADAPTERS
        .iter()
        .find(|row| row.usage.limit_sources().any(|read| read == source))
        .ok_or_else(|| refused(format!("no agent declares the limits source {source:?}")))?;
    if !kind.keeps_profile_accounts() {
        return Err(refused(format!(
            "{} keeps no profile accounts",
            kind.engine_kind
        )));
    }
    let place = place(env)?;
    let file = read_for(&place, id)?;
    let own = |profile: &Profile| {
        refused(format!(
            "the profile {} has no {} account of its own",
            profile.name, kind.label
        ))
    };
    match account_of(&place.home, &file, id, kind.id) {
        Ok((profile, _)) if profile.account.is_none() => Err(own(profile)),
        Ok((_, account)) => Ok(account),
        Err(Unusable::Gone | Unusable::Removing(_)) => Err(HostError::new(
            ErrorCode::NotFound,
            format!("This machine has no profile {}", id.0),
        )),
        Err(Unusable::OtherAgent(profile)) => Err(own(profile)),
        Err(Unusable::Unresolved(profile, refusal)) => Err(refused(format!(
            "the profile {} cannot be read here: {refusal}",
            profile.name
        ))),
    }
}

/// The machine's profiles as a list says them: the file's, then its copies'.
fn listed(home: &Path, file: &File, judged: Judged, values: bool) -> ProfileList {
    let copies: Vec<Stored> = copies_read(home)
        .unwrap_or_default()
        .into_iter()
        .map(|profile| Stored {
            profile,
            removing: false,
            shares: false,
            linked: false,
        })
        .collect();
    let places: BTreeMap<(&ProfileId, u64), &ProfilePlace> = judged
        .reports
        .iter()
        .flatten()
        .map(|report| ((&report.id, report.version), &report.place))
        .collect();
    let profiles: Vec<ListedProfile> = file
        .profiles
        .iter()
        .chain(&copies)
        .map(|stored| {
            let profile = &stored.profile;
            let facts = account_facts(home, stored);
            ListedProfile {
                id: profile.id.clone(),
                kind: profile.kind.clone(),
                name: profile.name.clone(),
                account: profile.account.clone(),
                program: profile.program.clone(),
                env_keys: profile.env.iter().map(|(key, _)| key.clone()).collect(),
                empty_env_keys: profile
                    .env
                    .iter()
                    .filter(|(_, value)| value.is_empty())
                    .map(|(key, _)| key.clone())
                    .collect(),
                env: values.then(|| profile.env.clone()),
                version: profile.version,
                removing: stored.removing,
                place: places
                    .get(&(&profile.id, profile.version))
                    .map(|place| (*place).clone()),
                login: facts.login,
                account_variables: facts.variables,
                account_key: facts.key,
                program_words: facts.words
                    || profile
                        .program
                        .as_deref()
                        .and_then(|program| program_start(program).ok())
                        .is_some_and(|start| !start.leading.is_empty()),
                shares: stored.shares,
            }
        })
        .collect();
    ProfileList {
        version: file.version,
        who: whose(home, &profiles),
        profiles,
        defaults: file.defaults.clone(),
        unjudged: judged.unjudged,
    }
}

/// Whose each agent's accounts are: its default one, then those of `listed`
/// with an account of its own that the agent's own program is signed in to (a
/// program of its own signs in its own way, D-16).
fn whose(home: &Path, listed: &[ListedProfile]) -> BTreeMap<String, BTreeMap<String, AccountWho>> {
    hide_agent_adapter::ADAPTERS
        .iter()
        .filter_map(|adapter| {
            let own = listed.iter().filter(|profile| {
                profile.kind == adapter.id
                    && profile.id.copy().is_none()
                    && profile.account.is_some()
                    && profile.program.is_none()
                    && !profile.removing
                    && profile.login != Some(ProfileLogin::SignedOut)
            });
            let accounts = std::iter::once(Profile::builtin_default(adapter.id))
                .chain(own.map(|profile| Profile {
                    id: profile.id.clone(),
                    account: profile.account.clone(),
                    ..Profile::builtin_default(adapter.id)
                }))
                .filter_map(|profile| {
                    let account = resolved(adapter, home, &profile).ok()?;
                    Some((profile.id, account))
                });
            let whose = crate::account_sign_in::whose(adapter.id, accounts);
            (!whose.is_empty()).then(|| (adapter.id.to_owned(), whose))
        })
        .collect()
}

/// A file after a change, and what the change needs of the kit.
struct Changed {
    file: File,
    added: Option<ProfileId>,
    /// The change touches an account, so the kit installs or takes out.
    install: bool,
}

fn refused(field: ProfileField, reason: ProfileReason, text: impl Into<String>) -> ProfileRefusal {
    ProfileRefusal {
        field,
        text: text.into(),
        env_key: None,
        reason: Some(reason),
        limit: None,
    }
}

/// A refusal about a bound, which the screen names.
fn over(
    field: ProfileField,
    reason: ProfileReason,
    limit: usize,
    text: impl Into<String>,
) -> ProfileRefusal {
    ProfileRefusal {
        limit: Some(limit as u64),
        ..refused(field, reason, text)
    }
}

fn change(home: &Path, file: &File, op: ProfileOp) -> Result<Changed, ProfileRefusal> {
    let mut file = file.clone();
    let version = file.version + 1;
    let mut added = None;
    let mut install = false;
    match op {
        ProfileOp::Add {
            kind,
            name,
            account,
            program,
            env,
            default,
            shares,
            new_account,
        } => {
            let kind = agent(&kind)?;
            let name = named(&file, &kind, &name, None)?;
            if file.profiles.len() >= MAX_PROFILES {
                return Err(over(
                    ProfileField::Profile,
                    ProfileReason::ProfilesFull,
                    MAX_PROFILES,
                    format!("This machine already keeps {MAX_PROFILES} profiles"),
                ));
            }
            let id = new_id(&file, &kind, &name);
            let account = if new_account {
                Some(new_place(home, &file, &kind, &name, &id)?)
            } else {
                account.map(|account| expanded(account, home))
            };
            let profile = Profile {
                id,
                kind: kind.clone(),
                name,
                account,
                program: program_of(program)?,
                env,
                version,
            };
            checked(home, &profile)?;
            hide_kit::prepare_account(home, &profile).map_err(|text| {
                refused(
                    ProfileField::Account,
                    ProfileReason::AccountUnprepared,
                    text,
                )
            })?;
            if new_account {
                own_port(home, &file, &profile).map_err(|error| {
                    // Nothing was in the folder before this add made it.
                    if let Some(AccountRef::Folder(folder)) = &profile.account {
                        let _ = std::fs::remove_dir_all(folder);
                    }
                    refused(
                        ProfileField::Account,
                        ProfileReason::AccountUnprepared,
                        format!("its server's port could not be written: {error}"),
                    )
                })?;
            }
            if default {
                file.defaults.insert(kind, profile.id.clone());
            }
            added = Some(profile.id.clone());
            install = profile.account.is_some();
            file.profiles.push(Stored {
                profile,
                removing: false,
                shares,
                linked: shares,
            });
        }
        ProfileOp::Edit {
            id,
            name,
            program,
            env,
        } => {
            let at = live(&file, &id)?;
            let kind = file.profiles[at].profile.kind.clone();
            let name = named(&file, &kind, &name, Some(&id))?;
            let profile = Profile {
                name,
                program: program_of(program)?,
                env,
                version,
                ..file.profiles[at].profile.clone()
            };
            checked(home, &profile)?;
            file.profiles[at].profile = profile;
        }
        ProfileOp::Share { id, on } => {
            let at = live(&file, &id)?;
            file.profiles[at].shares = on;
            file.profiles[at].linked |= on;
            file.profiles[at].profile.version = version;
        }
        ProfileOp::Default { kind, id } => {
            let kind = agent(&kind)?;
            if id.is_default() {
                file.defaults.remove(&kind);
            } else {
                let at = live(&file, &id)?;
                if file.profiles[at].profile.kind != kind {
                    return Err(refused(
                        ProfileField::Profile,
                        ProfileReason::ProfileOtherKind,
                        format!("{} is not a profile of {kind}", id.0),
                    ));
                }
                file.defaults.insert(kind, id);
            }
        }
        ProfileOp::Remove { id } => {
            let at = live(&file, &id)?;
            let stored = &mut file.profiles[at];
            stored.removing = true;
            stored.profile.version = version;
            file.defaults.retain(|_, default| *default != id);
            install = true;
        }
    }
    file.version = version;
    Ok(Changed {
        file,
        added,
        install,
    })
}

/// The agent `kind` names, by the id its profiles are kept under.
fn agent(kind: &str) -> Result<String, ProfileRefusal> {
    hide_kit::agents::adapter(kind)
        .map(|adapter| adapter.id.to_owned())
        .ok_or_else(|| {
            refused(
                ProfileField::Kind,
                ProfileReason::KindUnknown,
                format!("Hide keeps no profiles for an agent named {kind}"),
            )
        })
}

/// The index of the profile `id`, which is in use.
fn live(file: &File, id: &ProfileId) -> Result<usize, ProfileRefusal> {
    if id.is_default() {
        return Err(refused(
            ProfileField::Profile,
            ProfileReason::ProfileBuiltin,
            "The built-in profile cannot be changed or removed",
        ));
    }
    let at = file
        .profiles
        .iter()
        .position(|stored| stored.profile.id == *id)
        .ok_or_else(|| {
            refused(
                ProfileField::Profile,
                ProfileReason::ProfileMissing,
                format!("This machine has no profile {}", id.0),
            )
        })?;
    if file.profiles[at].removing {
        return Err(refused(
            ProfileField::Profile,
            ProfileReason::ProfileRemoving,
            "The profile is being removed",
        ));
    }
    Ok(at)
}

/// `name` as a profile of `kind` may take it: unique among the agent's
/// profiles (D-30), apart from the profile `own`.
fn named(
    file: &File,
    kind: &str,
    name: &str,
    own: Option<&ProfileId>,
) -> Result<String, ProfileRefusal> {
    let name = name.trim();
    if name.is_empty() {
        return Err(refused(
            ProfileField::Name,
            ProfileReason::NameEmpty,
            "A profile needs a name",
        ));
    }
    if name.len() > MAX_NAME_BYTES {
        return Err(over(
            ProfileField::Name,
            ProfileReason::NameLong,
            MAX_NAME_BYTES,
            format!("A profile's name is at most {MAX_NAME_BYTES} bytes"),
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(refused(
            ProfileField::Name,
            ProfileReason::NameControl,
            "A profile's name cannot hold a control character",
        ));
    }
    if name.eq_ignore_ascii_case(&Profile::builtin_default(kind).name) {
        return Err(refused(
            ProfileField::Name,
            ProfileReason::NameBuiltin,
            "The built-in profile already has that name",
        ));
    }
    let taken = file.profiles.iter().any(|stored| {
        stored.profile.kind == kind
            && Some(&stored.profile.id) != own
            && stored.profile.name.eq_ignore_ascii_case(name)
    });
    if taken {
        return Err(refused(
            ProfileField::Name,
            ProfileReason::NameTaken,
            format!("{kind} already has a profile named {name}"),
        ));
    }
    Ok(name.to_owned())
}

fn program_of(program: Option<String>) -> Result<Option<String>, ProfileRefusal> {
    let Some(program) = program.filter(|program| !program.trim().is_empty()) else {
        return Ok(None);
    };
    if program.len() > MAX_PROGRAM_BYTES || program.contains('\0') {
        return Err(over(
            ProfileField::Program,
            ProfileReason::ProgramLong,
            MAX_PROGRAM_BYTES,
            format!("A program is at most {MAX_PROGRAM_BYTES} bytes, with no NUL"),
        ));
    }
    Ok(Some(program))
}

/// A folder spelled with `~` expanded under `home`, once, as it is stored
/// (D-15); everything else as it was given, a final separator included.
fn expanded(account: AccountRef, home: &Path) -> AccountRef {
    match account {
        AccountRef::Folder(folder) if folder == "~" => {
            AccountRef::Folder(home.display().to_string())
        }
        AccountRef::Folder(folder) => match folder
            .strip_prefix("~/")
            .or_else(|| folder.strip_prefix("~\\").filter(|_| cfg!(windows)))
        {
            Some(rest) => AccountRef::Folder(home.join(rest).display().to_string()),
            None => AccountRef::Folder(folder),
        },
        name => name,
    }
}

/// The profile as the agent's definition takes it (D-15, D-29).
fn checked(home: &Path, profile: &Profile) -> Result<(), ProfileRefusal> {
    let adapter = hide_agent_adapter::adapter(&profile.kind).ok_or_else(|| {
        refused(
            ProfileField::Kind,
            ProfileReason::KindUnknown,
            format!("Hide keeps no profiles for an agent named {}", profile.kind),
        )
    })?;
    adapter
        .resolve(profile, &NodeEnv::new(Some(home.to_path_buf())))
        .map(drop)
        .map_err(|refusal| {
            let text = refusal.to_string();
            let mut limit = None;
            let (field, reason, env_key) = match refusal {
                Refusal::OtherAgent => (ProfileField::Kind, ProfileReason::KindUnknown, None),
                Refusal::NodeVariable { .. } | Refusal::NodeAccountName { .. } => {
                    (ProfileField::Profile, ProfileReason::NodeVariable, None)
                }
                Refusal::NoAccountHome => (
                    ProfileField::Account,
                    ProfileReason::AccountHomeMissing,
                    None,
                ),
                Refusal::AccountUnsupported { .. } => (
                    ProfileField::Account,
                    ProfileReason::AccountUnsupported,
                    None,
                ),
                Refusal::AccountKind { by: By::Name } => {
                    (ProfileField::Account, ProfileReason::AccountNeedsName, None)
                }
                Refusal::AccountKind { .. } => (
                    ProfileField::Account,
                    ProfileReason::AccountNeedsFolder,
                    None,
                ),
                Refusal::AccountEmpty => (ProfileField::Account, ProfileReason::AccountEmpty, None),
                Refusal::AccountRelative => {
                    (ProfileField::Account, ProfileReason::AccountRelative, None)
                }
                Refusal::AccountIsDefault => {
                    (ProfileField::Account, ProfileReason::AccountIsDefault, None)
                }
                Refusal::AccountName => (ProfileField::Account, ProfileReason::AccountName, None),
                Refusal::TooManyVariables { limit: most } => {
                    limit = Some(most as u64);
                    (ProfileField::Env, ProfileReason::EnvTooMany, None)
                }
                Refusal::VariableName => (ProfileField::Env, ProfileReason::EnvName, None),
                Refusal::VariableReserved { key } => {
                    (ProfileField::Env, ProfileReason::EnvReserved, Some(key))
                }
                Refusal::VariableRepeated { key } => {
                    (ProfileField::Env, ProfileReason::EnvRepeated, Some(key))
                }
                Refusal::VariableValue { key } => {
                    (ProfileField::Env, ProfileReason::EnvValue, Some(key))
                }
            };
            ProfileRefusal {
                field,
                text,
                env_key,
                reason: Some(reason),
                limit,
            }
        })
}

/// A stable id no profile of the file has: what a start, an agent's record
/// and a project's choice name the profile by, kept across a rename.
/// The place of a new account of `kind`, for an agent that signs one in on its
/// own screen (`[account.new]`): below the agent's own folder of accounts
/// where it has one, else Hide's. It is called as the profile is where that
/// can name a folder nothing is in yet, else by the profile's id.
fn new_place(
    home: &Path,
    file: &File,
    kind: &str,
    name: &str,
    id: &ProfileId,
) -> Result<AccountRef, ProfileRefusal> {
    let adapter = hide_agent_adapter::adapter(kind);
    let rule = adapter.and_then(|adapter| adapter.account_rule());
    let Some((adapter, rule)) = adapter
        .zip(rule)
        .filter(|(_, rule)| rule.new_account.is_some())
    else {
        return Err(refused(
            ProfileField::Account,
            ProfileReason::AccountUnsupported,
            format!("Hide makes no new account of {kind} this way"),
        ));
    };
    let node = NodeEnv::new(Some(home.to_path_buf()));
    let below = hide_agent_adapter::new_account_below(rule, &node)
        .unwrap_or_else(|| hide_kit::layout::accounts(home, kind));
    let at = |part: &str| match rule.by {
        By::Name => AccountRef::Name(part.to_owned()),
        By::Folder | By::None => AccountRef::Folder(below.join(part).display().to_string()),
    };
    let nothing_at = |path: &Path| std::fs::symlink_metadata(path).is_err();
    let free = |account: &AccountRef| {
        let profile = Profile {
            account: Some(account.clone()),
            ..Profile::builtin_default(kind)
        };
        let kept = file.profiles.iter().map(|stored| &stored.profile);
        let named = kept.filter(|other| other.kind == kind);
        named
            .into_iter()
            .all(|other| other.account.as_ref() != Some(account))
            && resolved(adapter, home, &profile)
                .is_ok_and(|account| account.folder().is_some_and(nothing_at))
    };
    let called = name.to_ascii_lowercase();
    let plain = hide_platform::path::portable_name(&called) && called != "default";
    Ok(Some(at(&called))
        .filter(|account| plain && free(account))
        .unwrap_or_else(|| at(&id.0)))
}

/// Gives the new account of `profile` a port for the agent's own server, for
/// an agent whose accounts would share one (`[account.new] port`): one no
/// other profile of it has and nothing listens on.
fn own_port(home: &Path, file: &File, profile: &Profile) -> std::io::Result<()> {
    use sha2::{Digest, Sha256};
    /// Below what any system hands out by itself.
    const PORTS: std::ops::Range<u16> = 20_000..32_000;
    let node = NodeEnv::new(Some(home.to_path_buf()));
    let written = |profile: &Profile| {
        let adapter = hide_agent_adapter::adapter(&profile.kind)?;
        let account = resolved(adapter, home, profile).ok()?;
        hide_agent_adapter::port_file(adapter.account_rule()?, &account, &node)
    };
    let Some((path, key)) = written(profile) else {
        return Ok(());
    };
    let port_in = |(path, key): (PathBuf, &str)| -> Option<u64> {
        let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        kept.get(key)?.as_u64()
    };
    let others: Vec<u64> = file
        .profiles
        .iter()
        .filter(|stored| stored.profile.kind == profile.kind)
        .filter_map(|stored| port_in(written(&stored.profile)?))
        .collect();
    let digest = Sha256::digest(profile.id.0.as_bytes());
    let first = usize::from(u16::from_le_bytes([digest[0], digest[1]]));
    let port = (0..PORTS.len())
        .filter_map(|step| PORTS.clone().nth((first + step) % PORTS.len()))
        .filter(|port| !others.contains(&u64::from(*port)))
        .find(|port| std::net::TcpListener::bind(("127.0.0.1", *port)).is_ok())
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::AddrInUse))?;
    if let Some(folder) = path.parent() {
        hide_platform::fs::private::create_dir_all(folder)?;
    }
    let text = serde_json::json!({ key: port }).to_string();
    hide_platform::fs::atomic::write_file(
        &path,
        text.as_bytes(),
        hide_platform::fs::Access::Private,
    )
    .map(drop)
}

fn new_id(file: &File, kind: &str, name: &str) -> ProfileId {
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let mut hash = Sha256::new();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        hash.update(now.as_nanos().to_le_bytes());
        hash.update(std::process::id().to_le_bytes());
        hash.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        hash.update(kind.as_bytes());
        hash.update([0]);
        hash.update(name.as_bytes());
        let digest = hash.finalize();
        let id = ProfileId(format!(
            "p-{}",
            digest[..8]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ));
        if !id.is_default() && file.profiles.iter().all(|stored| stored.profile.id != id) {
            return id;
        }
    }
}

fn log(kind: &str, reason: &str) {
    hide_platform::diagnostic!(serde_json::json!({
        "component": "profiles",
        "kind": kind,
        "reason": reason,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Call, KitAction};
    use crate::serve::{KitPlace, handle_in};
    use serde_json::Value;

    /// A node of a machine whose home and state folder are a temporary
    /// folder's, with a desktop package of its own. The agents' pieces are
    /// the kit's tests' (`hide_kit`'s `profile_cases`); these hold what the
    /// node keeps and answers.
    struct Node {
        _dir: tempfile::TempDir,
        root: PathBuf,
        env: Env,
    }

    impl Node {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
            let home = root.join("home");
            let state = root.join("state");
            let kit = root.join("kit");
            for folder in [&home, &state, &kit] {
                hide_platform::fs::private::create_dir_all(folder).unwrap();
            }
            let mut env = Env::standalone(Some(home));
            env.install.kit = KitPlace::Bundled(kit);
            env.state = Some(state);
            // Raised, so the kit asks no login shell for its search: what it
            // finds then is the process's own `PATH`, which these tests
            // never depend on.
            env.stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            Self {
                _dir: dir,
                root,
                env,
            }
        }

        fn home(&self) -> &Path {
            self.env.home.as_deref().unwrap()
        }

        fn call(&self, call: Call) -> HostResult<Value> {
            handle_in(call, &self.env)
        }

        fn list(&self, values: bool) -> ProfileList {
            serde_json::from_value(self.call(Call::ProfileList { values }).unwrap()).unwrap()
        }

        fn apply(&self, change: ProfileOp) -> ProfileApplied {
            let expected_version = self.list(false).version;
            serde_json::from_value(
                self.call(Call::ProfileApply {
                    change,
                    expected_version,
                })
                .unwrap(),
            )
            .unwrap()
        }
    }

    /// The links in the account `theirs` into the default one, `ours`, by the
    /// path each leads to.
    fn links(ours: &Path, theirs: &Path) -> Vec<String> {
        let mut links = Vec::new();
        for under in ["", "skills/"] {
            for entry in std::fs::read_dir(theirs.join(under)).into_iter().flatten() {
                let name = format!("{under}{}", entry.unwrap().file_name().to_string_lossy());
                if hide_platform::fs::link::is_link_to(&theirs.join(&name), &ours.join(&name)) {
                    links.push(name);
                }
            }
        }
        links.sort();
        links
    }

    fn write_all(folder: &Path, paths: &[&str]) {
        for path in paths {
            let at = folder.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, path).unwrap();
        }
    }

    /// The list says whose each account is, the default one's too, and which
    /// earlier one another is signed in as; it says nothing of one that is
    /// signed out or runs a program of its own.
    #[test]
    fn a_list_says_whose_each_account_is_and_which_are_the_same_one() {
        let node = Node::new();
        let sign_in = |folder: &str, person: &str| {
            let at = node.home().join(folder);
            std::fs::create_dir_all(&at).unwrap();
            let email = format!("{person}@example.invalid");
            let kept = serde_json::json!({"https://sign.in::client": {
                "key": "k", "user_id": person, "email": email,
            }});
            std::fs::write(at.join("auth.json"), kept.to_string()).unwrap();
        };
        assert!(node.list(false).who.is_empty(), "nobody is signed in");
        for (folder, person) in [
            (".grok", "me"),
            ("one", "you"),
            ("two", "me"),
            ("own", "you"),
        ] {
            sign_in(folder, person);
        }
        let added = |name: &str, program: Option<&str>| {
            let mut op = add("grok", name, folder(&format!("~/{name}")));
            if let ProfileOp::Add { program: to, .. } = &mut op {
                *to = program.map(str::to_owned);
            }
            node.apply(op).added.expect("it is added").0
        };
        let (one, two) = (added("one", None), added("two", None));
        added("own", Some("/bin/grok-by-another-way"));
        added("out", None);
        let who = |name: &str, same_as: Option<&str>| AccountWho {
            name: format!("{name}@example.invalid"),
            same_as: same_as.map(str::to_owned),
        };
        let whose = BTreeMap::from([
            ("default".to_owned(), who("me", None)),
            (one, who("you", None)),
            (two, who("me", Some("default"))),
        ]);
        assert_eq!(
            node.list(false).who,
            BTreeMap::from([("grok".to_owned(), whose)])
        );
    }

    /// A sharing account has the default one's rules, skills and commands by
    /// link, those made since its last start too, and goes on without the ones
    /// that are gone. What the operator put there, the skills the kit writes
    /// or once wrote and the settings are never links, and one that stops
    /// sharing loses the links alone.
    #[test]
    fn a_sharing_account_has_what_the_operator_put_in_the_default_one() {
        let node = Node::new();
        let (ours, theirs) = (node.home().join(".claude"), node.home().join("two"));
        let made = [
            "CLAUDE.md",
            "settings.json",
            "commands/ship.md",
            "skills/mine/SKILL.md",
            "skills/both/SKILL.md",
            "skills/hide/SKILL.md",
            "skills/hide-plan/SKILL.md",
        ];
        write_all(&ours, &made);
        write_all(&theirs, &["skills/both/SKILL.md"]);
        let two = node.apply(add("claude-code", "two", folder("~/two")));
        assert!(links(&ours, &theirs).is_empty(), "nobody said to share");
        let id = two.added.expect("it is added");
        let share = |on: bool| node.apply(ProfileOp::Share { id: id.clone(), on });
        assert!(share(true).list.profiles[0].shares);
        let shared = ["CLAUDE.md", "commands", "skills/mine"];
        assert_eq!(links(&ours, &theirs), shared);

        write_all(&ours, &["agents/reviewer.md", "skills/new/SKILL.md"]);
        std::fs::remove_file(ours.join("CLAUDE.md")).unwrap();
        std::fs::remove_dir_all(ours.join("skills/mine")).unwrap();
        launch(&node.env, "claude-code", &id).unwrap();
        assert_eq!(links(&ours, &theirs), ["agents", "commands", "skills/new"]);
        assert!(std::fs::symlink_metadata(theirs.join("skills/mine")).is_err());

        assert!(!share(false).list.profiles[0].shares);
        assert!(links(&ours, &theirs).is_empty());
        assert!(theirs.join("skills/both/SKILL.md").is_file());
        assert!(ours.join("skills/new/SKILL.md").is_file());
    }

    /// The links go with the last profile that shares the account, and what a
    /// node left of them before it ended goes at the next change.
    #[test]
    fn an_account_shares_until_the_last_profile_that_does_is_gone() {
        let node = Node::new();
        let (ours, theirs) = (node.home().join(".claude"), node.home().join("two"));
        write_all(&ours, &["commands/ship.md"]);
        let mut ids = Vec::new();
        for name in ["one", "other"] {
            let mut op = add("claude-code", name, folder("~/two"));
            if let ProfileOp::Add { shares, .. } = &mut op {
                *shares = true;
            }
            ids.push(node.apply(op).added.expect("it is added"));
        }
        assert_eq!(links(&ours, &theirs), ["commands"]);
        node.apply(ProfileOp::Remove { id: ids[0].clone() });
        assert_eq!(links(&ours, &theirs), ["commands"]);
        node.apply(ProfileOp::Remove { id: ids[1].clone() });
        assert!(links(&ours, &theirs).is_empty());
        assert!(node.list(false).profiles.is_empty());

        let place = place(&node.env).unwrap();
        let left = node.apply(add("claude-code", "left", folder("~/two")));
        hide_platform::fs::link::create_link(&ours.join("commands"), &theirs.join("commands"))
            .unwrap();
        node.apply(ProfileOp::Share {
            id: left.added.clone().unwrap(),
            on: false,
        });
        assert_eq!(links(&ours, &theirs), ["commands"], "it is the operator's");
        let mut file = load(&place.file).unwrap();
        file.profiles[0].linked = true;
        save(&place.file, &file).unwrap();
        launch(&node.env, "claude-code", &left.added.unwrap()).unwrap();
        assert!(links(&ours, &theirs).is_empty());

        // A removal the node ended in the middle of is done by its next pass,
        // with the default account's folder gone meanwhile.
        hide_platform::fs::link::create_link(&ours.join("commands"), &theirs.join("commands"))
            .unwrap();
        let mut file = load(&place.file).unwrap();
        (file.profiles[0].removing, file.profiles[0].linked) = (true, true);
        save(&place.file, &file).unwrap();
        std::fs::remove_dir_all(&ours).unwrap();
        let judged = judge(&node.env, Some(BTreeSet::new()));
        settle_after_kit(&node.env, &judged.reports.expect("the kit answers"));
        assert!(std::fs::symlink_metadata(theirs.join("commands")).is_err());
        assert!(load(&place.file).unwrap().profiles.is_empty());
    }

    /// An account a sign-in made is the operator's once a profile names it, by
    /// `~` too: its mark goes, and when the node ended before it took the mark
    /// off, the profile's removal does, so no later sign-in removes the folder.
    #[test]
    fn a_named_account_is_never_one_to_remove() {
        let node = Node::new();
        let folder = hide_kit::layout::accounts(node.home(), "claude-code").join("1");
        hide_platform::fs::private::create_dir_all(&folder).unwrap();
        let mark = folder.join(crate::account_sign_in::MARK);
        std::fs::write(&mark, "").unwrap();
        let spelled = AccountRef::Folder("~/.hide/accounts/claude-code/1".into());
        let added = node.apply(add("claude-code", "mine", Some(spelled)));
        let id = added.added.expect("it is added");
        assert!(!mark.exists());

        std::fs::write(&mark, "").unwrap();
        node.apply(ProfileOp::Remove { id });
        assert!(folder.is_dir() && !mark.exists());
    }

    fn add(kind: &str, name: &str, account: Option<AccountRef>) -> ProfileOp {
        add_with(kind, name, account, &[], false)
    }

    fn add_with(
        kind: &str,
        name: &str,
        account: Option<AccountRef>,
        env: &[(&str, &str)],
        default: bool,
    ) -> ProfileOp {
        ProfileOp::Add {
            kind: kind.to_owned(),
            name: name.to_owned(),
            account,
            program: None,
            env: env
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
            default,
            shares: false,
            new_account: false,
        }
    }

    fn folder(path: &str) -> Option<AccountRef> {
        Some(AccountRef::Folder(path.to_owned()))
    }

    fn refusal(applied: &ProfileApplied) -> &ProfileRefusal {
        applied
            .refused
            .as_ref()
            .unwrap_or_else(|| panic!("not refused: {applied:?}"))
    }

    #[test]
    fn an_added_profile_is_kept_with_its_account_expanded_and_made_private() {
        let node = Node::new();

        let applied = node.apply(add_with(
            "claude",
            "work",
            folder("~/accounts/work/"),
            &[("ANTHROPIC_BASE_URL", "https://gw.example")],
            false,
        ));

        assert_eq!(applied.refused, None, "{applied:?}");
        let id = applied.added.clone().unwrap();
        let account = node.home().join("accounts/work");
        let listed = &applied.list.profiles[0];
        assert_eq!(listed.id, id);
        assert_eq!(listed.kind, "claude-code", "kept under the agent's id");
        assert_eq!(
            listed.account,
            Some(AccountRef::Folder(format!("{}/", account.display()))),
            "`~` expanded once, the final separator kept"
        );
        assert_eq!(listed.env_keys, ["ANTHROPIC_BASE_URL"]);
        assert_eq!(listed.env, None, "no value unless asked");
        assert!(
            matches!(&listed.place, Some(ProfilePlace::Own { folder, .. }) if Path::new(folder) == account),
            "{listed:?}"
        );
        assert!(account.is_dir());
        // Private on every system: mode 0700 on Unix, an access list that
        // names only this account on Windows.
        for made in [node.home().join("accounts"), account.clone()] {
            assert!(
                hide_platform::fs::private::is_private(&made).unwrap(),
                "{}",
                made.display()
            );
        }
        let read = node.list(true);
        assert_eq!(read.version, applied.list.version);
        assert_eq!(
            read.profiles[0].env,
            Some(vec![(
                "ANTHROPIC_BASE_URL".to_owned(),
                "https://gw.example".to_owned()
            )])
        );
    }

    #[test]
    fn a_change_made_against_an_older_list_is_a_conflict() {
        let node = Node::new();
        node.apply(add("claude-code", "one", None));

        let stale = node
            .call(Call::ProfileApply {
                change: add("claude-code", "two", None),
                expected_version: 0,
            })
            .unwrap_err();

        assert_eq!(stale.code, ErrorCode::Conflict);
        assert_eq!(node.list(false).profiles.len(), 1);
    }

    #[test]
    fn each_refusal_names_its_field_and_saves_nothing() {
        let node = Node::new();
        node.apply(add("claude-code", "work", None));
        let shared = node.root.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        crate::widen::widen(&shared, true);
        let reserved = add_with(
            "claude-code",
            "reserved",
            None,
            &[("CLAUDE_CONFIG_DIR", "/elsewhere")],
            false,
        );
        let forbidden = add_with(
            "codex",
            "forbidden",
            None,
            &[("CODEX_SQLITE_HOME", "/elsewhere")],
            false,
        );
        let mut cases = vec![
            (
                add("gemini", "x", None),
                ProfileField::Kind,
                None,
                ProfileReason::KindUnknown,
            ),
            (
                add("claude-code", "Work", None),
                ProfileField::Name,
                None,
                ProfileReason::NameTaken,
            ),
            (
                add("claude-code", "default", None),
                ProfileField::Name,
                None,
                ProfileReason::NameBuiltin,
            ),
            (
                add("claude-code", "rel", folder("accounts")),
                ProfileField::Account,
                None,
                ProfileReason::AccountRelative,
            ),
            (
                reserved,
                ProfileField::Env,
                Some("CLAUDE_CONFIG_DIR"),
                ProfileReason::EnvReserved,
            ),
            (
                forbidden,
                ProfileField::Env,
                Some("CODEX_SQLITE_HOME"),
                ProfileReason::EnvReserved,
            ),
        ];
        if cfg!(unix) {
            cases.push((
                add("claude-code", "open", folder(&shared.display().to_string())),
                ProfileField::Account,
                None,
                ProfileReason::AccountUnprepared,
            ));
        }
        let before = node.list(false);

        for (change, field, key, reason) in cases {
            let applied = node.apply(change.clone());
            let refused = refusal(&applied);
            assert_eq!(refused.field, field, "{change:?}: {refused:?}");
            // The screen words the reason; the text stays the CLI's.
            assert_eq!(refused.reason, Some(reason), "{change:?}: {refused:?}");
            assert_eq!(refused.env_key.as_deref(), key, "{change:?}");
            assert_eq!(applied.list.version, before.version, "{change:?}");
        }
        assert_eq!(node.list(false).profiles, before.profiles);
    }

    #[test]
    fn a_machine_keeps_at_most_64_profiles() {
        let node = Node::new();
        let place = place(&node.env).unwrap();
        let file = File {
            format: FORMAT,
            version: 1,
            profiles: (0..MAX_PROFILES)
                .map(|n| Stored {
                    profile: Profile {
                        id: ProfileId(format!("p-{n}")),
                        name: format!("p{n}"),
                        version: 1,
                        ..Profile::builtin_default("claude-code")
                    },
                    removing: false,
                    shares: false,
                    linked: false,
                })
                .collect(),
            defaults: BTreeMap::new(),
        };
        save(&place.file, &file).unwrap();

        let applied = node.apply(add("codex", "one more", None));

        let refused = refusal(&applied);
        assert_eq!(refused.field, ProfileField::Profile);
        assert!(refused.text.contains("64"), "{refused:?}");
        assert_eq!(refused.reason, Some(ProfileReason::ProfilesFull));
        assert_eq!(refused.limit, Some(64));
    }

    #[test]
    fn an_edit_keeps_the_account_and_a_removal_takes_the_profile_and_its_default() {
        let node = Node::new();
        let added = node.apply(add_with("claude-code", "work", folder("~/work"), &[], true));
        let id = added.added.clone().unwrap();
        assert_eq!(added.list.defaults.get("claude-code"), Some(&id));

        let edited = node.apply(ProfileOp::Edit {
            id: id.clone(),
            name: "office".to_owned(),
            program: Some("claude-gw".to_owned()),
            env: Vec::new(),
        });
        let profile = &edited.list.profiles[0];
        assert_eq!(edited.refused, None, "{edited:?}");
        assert_eq!(
            (profile.name.as_str(), profile.program.as_deref()),
            ("office", Some("claude-gw"))
        );
        assert_eq!(profile.account, added.list.profiles[0].account);
        assert!(profile.version > added.list.profiles[0].version);

        let removed = node.apply(ProfileOp::Remove { id: id.clone() });

        assert_eq!(removed.refused, None, "{removed:?}");
        assert!(removed.list.profiles.is_empty(), "{removed:?}");
        assert!(removed.list.defaults.is_empty());
        assert_eq!(node.list(false).profiles, Vec::new());
        let gone = node.call(Call::ProfileInstall { profile: id }).unwrap_err();
        assert_eq!(gone.code, ErrorCode::NotFound);
    }

    /// The node on a folder a split left keeps nothing
    /// (`KitPlace::KeptByAccount`): a profile's own account reads as the
    /// account's own Hide's, in the profile list and in the kit's answer,
    /// and a removed profile leaves the file at once, since this node put
    /// nothing in its account.
    #[test]
    fn a_node_that_keeps_nothing_reads_a_profiles_account_as_the_accounts_own() {
        let mut node = Node::new();
        node.env.install.kit = KitPlace::KeptByAccount;
        let added = node.apply(add("claude-code", "work", folder("~/work")));
        assert_eq!(added.refused, None, "{added:?}");
        let id = added.added.clone().unwrap();
        let kept_by_account = |place: Option<&hide_kit::ProfilePlace>| match place {
            Some(hide_kit::ProfilePlace::Own {
                hook: Some(hook), ..
            }) => {
                hook.state == hide_kit::ComponentState::Absent
                    && hook.why.as_ref().map(|why| why.cause)
                        == Some(hide_kit::PartCause::OtherInstall)
            }
            _ => false,
        };
        let listed = node.list(false);
        assert!(
            kept_by_account(listed.profiles[0].place.as_ref()),
            "{listed:?}"
        );
        let answer = crate::kit::handle(KitAction::Status, "", &[], &node.env).unwrap();
        let reports: Vec<hide_kit::ProfileReport> =
            serde_json::from_value(answer["profiles"].clone()).unwrap();
        assert!(
            reports
                .iter()
                .any(|report| report.id == id && kept_by_account(Some(&report.place))),
            "{reports:?}"
        );

        let removed = node.apply(ProfileOp::Remove { id });

        assert_eq!(removed.refused, None, "{removed:?}");
        assert!(removed.list.profiles.is_empty(), "{removed:?}");
        assert_eq!(node.list(false).profiles, Vec::new());
    }

    #[test]
    fn a_profiles_worktree_trust_is_written_in_its_account_and_a_gone_profile_is_refused() {
        let node = Node::new();
        let id = node
            .apply(add("claude-code", "work", folder("~/accounts/work")))
            .added
            .unwrap();
        let tree = node.root.join("repo-task");
        std::fs::create_dir_all(tree.join(".git")).unwrap();
        let tree = hide_platform::fs::identity::canonical(&tree).unwrap();
        // Claude Code reads resolved folder keys with forward slashes on Windows too.
        let key = hide_platform::path::to_wire(&tree).unwrap();
        let trust = |profile: Option<ProfileId>| {
            node.call(Call::AgentTrust {
                agent: "claude".to_owned(),
                path: hide_platform::path::to_wire(&tree).unwrap(),
                trusted: true,
                profile,
            })
        };
        let trusted = |file: &Path| {
            std::fs::read(file).ok().is_some_and(|bytes| {
                serde_json::from_slice::<Value>(&bytes).unwrap()["projects"]
                    .get(&key)
                    .is_some()
            })
        };
        let in_account = node.home().join("accounts/work/.claude.json");
        let in_default = node.home().join(".claude.json");

        trust(Some(id.clone())).unwrap();
        assert!(trusted(&in_account));
        assert!(!trusted(&in_default), "the default account is not touched");
        trust(None).unwrap();
        assert!(trusted(&in_default));

        assert_eq!(
            node.apply(ProfileOp::Remove { id: id.clone() }).refused,
            None
        );
        let refused = trust(Some(id)).unwrap_err();
        assert!(
            refused.message.contains("no longer on this machine"),
            "{refused:?}"
        );
    }

    /// A node program `own` with the `hide` beside it, as every package
    /// places them.
    fn package(node: &Node) -> PathBuf {
        let bin = node.root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let hide = bin.join(format!("hide{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&hide, b"").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hide, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        bin.join(format!("hided{}", std::env::consts::EXE_SUFFIX))
    }

    #[test]
    fn a_profiles_start_carries_its_account_its_variables_and_the_hide_beside_the_node() {
        let node = Node::new();
        let own = package(&node);
        let added = node.apply(add_with(
            "claude-code",
            "work",
            folder("~/accounts/work/"),
            &[("ANTHROPIC_BASE_URL", "https://gw.example")],
            false,
        ));
        let id = added.added.clone().unwrap();
        let account = format!("{}/", node.home().join("accounts/work").display());
        // The list keys the account as the start does (D-12): the core
        // compares accounts by it and keys none itself.
        assert_eq!(
            added.list.profiles[0].account_key,
            Some(hide_agent_adapter::AccountKey::Folder(account.clone()))
        );

        // The built-in default has nothing of its own, and the same `hide` to
        // hand over what one start carries.
        let hide = own
            .with_file_name(format!("hide{}", std::env::consts::EXE_SUFFIX))
            .display()
            .to_string();
        let default = ProfileId::default_profile();
        assert_eq!(
            launch_beside(&node.env, "claude", &default, Some(&own)).unwrap(),
            ProfileLaunch::Ready(ProfileStart {
                name: Profile::builtin_default("claude").name,
                account: AccountKey::Default,
                version: Profile::builtin_default("claude").version,
                env: Vec::new(),
                program: None,
                exec: hide,
            })
        );

        let start = launch_beside(&node.env, "claude", &id, Some(&own)).unwrap();

        assert_eq!(
            start,
            ProfileLaunch::Ready(ProfileStart {
                name: "work".to_owned(),
                account: hide_agent_adapter::AccountKey::Folder(account.clone()),
                version: added.list.profiles[0].version,
                env: vec![
                    ("CLAUDE_CONFIG_DIR".to_owned(), account),
                    (
                        "ANTHROPIC_BASE_URL".to_owned(),
                        "https://gw.example".to_owned()
                    ),
                ],
                program: None,
                exec: own
                    .with_file_name(format!("hide{}", std::env::consts::EXE_SUFFIX))
                    .display()
                    .to_string(),
            })
        );
    }

    /// A copy the definition folder gives a folder of its own is one of the
    /// machine's profiles, made from the file as it is: an edit moves its
    /// version, so a start checked before it runs nothing older, the sessions
    /// of its folder are read, a file taken away takes it away, and neither
    /// the profile file nor the copy's folder is written.
    #[test]
    fn a_copys_profile_is_made_from_its_file_each_time_and_kept_nowhere() {
        let node = Node::new();
        let own = package(&node);
        let folder = hide_kit::layout::agent_definitions(node.home());
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("mine.toml");
        // A program every test machine finds stands in for the copy's own.
        let write = |home: &str| {
            std::fs::write(
                &file,
                format!(
                    "schema = 1\nid = \"mine\"\nname = \"Mine\"\nbased_on = \"grok\"\nexecutables = [\"git\"]\nhome = \"{home}\"\n"
                ),
            )
            .unwrap();
        };
        write("~/.mine");
        let id = ProfileId::of_copy("mine");
        let account = node.home().join(".mine").display().to_string();

        let list = node.list(false);
        let listed = &list.profiles[0];
        assert_eq!((&listed.id, listed.name.as_str()), (&id, "Mine"));
        assert_eq!(listed.kind, "grok", "under the agent it copies");
        assert_eq!(
            listed.account_variables,
            [("GROK_HOME".to_owned(), account.clone())]
        );
        let started = |node: &Node| match launch_beside(&node.env, "grok", &id, Some(&own)).unwrap()
        {
            ProfileLaunch::Ready(start) => start,
            other => panic!("the copy does not start: {other:?}"),
        };
        let start = started(&node);
        assert_eq!(start.version, listed.version);
        assert_eq!(start.env, [("GROK_HOME".to_owned(), account)]);
        assert!(start.program.is_some(), "its own program runs");
        let sessions = |folder: &str| {
            let place = place(&node.env).unwrap();
            let accounts = session_accounts(node.env.state.as_deref(), &place.home);
            let session = node.home().join(folder).join("sessions/x/y.jsonl");
            accounts
                .account_of(hide_session::Agent::Grok, &session)
                .is_some()
        };
        assert!(sessions(".mine"));

        write("~/.other-place");
        assert!(sessions(".other-place") && !sessions(".mine"));
        assert_ne!(started(&node).version, start.version);
        assert!(!node.home().join(".other-place").exists());
        assert!(!place(&node.env).unwrap().file.exists());

        std::fs::remove_file(&file).unwrap();
        assert!(node.list(false).profiles.is_empty());
        assert!(!sessions(".other-place"));
        assert_eq!(
            launch_beside(&node.env, "grok", &id, Some(&own)).unwrap(),
            ProfileLaunch::Gone
        );
    }

    /// A definition folder that cannot be read takes away its copies alone:
    /// the machine's own profiles are listed, changed and handed to the kit
    /// as ever, and only a call that names a copy says why it cannot.
    #[test]
    fn an_unreadable_definition_folder_leaves_the_machines_own_profiles_as_they_are() {
        let node = Node::new();
        let folder_file = hide_kit::layout::agent_definitions(node.home());
        std::fs::create_dir_all(folder_file.parent().unwrap()).unwrap();
        // A file in the folder's place cannot be listed on any system.
        std::fs::write(&folder_file, "").unwrap();

        let added = node.apply(add_with(
            "claude-code",
            "work",
            folder("~/accounts/work/"),
            &[],
            false,
        ));
        assert_eq!(added.refused, None);
        let id = added.added.unwrap();
        for list in [added.list, node.list(false)] {
            assert_eq!(list.profiles.len(), 1);
            assert_eq!(list.profiles[0].id, id);
        }
        let place = place(&node.env).unwrap();
        let session = node.home().join("accounts/work/projects/x/y.jsonl");
        assert!(
            session_accounts(node.env.state.as_deref(), &place.home)
                .account_of(hide_session::Agent::Claude, &session)
                .is_some()
        );
        let own = package(&node);
        let named = launch_beside(&node.env, "grok", &ProfileId::of_copy("mine"), Some(&own));
        assert!(
            named
                .unwrap_err()
                .message
                .contains("definition folder could not be read")
        );
    }

    /// A gateway wrapper of the profile tests, a program this account can
    /// start: a script on Unix, a batch file on Windows.
    fn gateway(node: &Node, body: &str) -> PathBuf {
        #[cfg(unix)]
        {
            let program = node.root.join("claude-gw");
            crate::executable_fixture::write_executable(&program, &format!("#!/bin/sh\n{body}\n"));
            program
        }
        #[cfg(windows)]
        {
            let _ = body;
            let program = node.root.join("claude-gw.cmd");
            std::fs::write(&program, "@echo off\r\n").unwrap();
            program
        }
    }

    /// An agent that signs in on its own screen gets the place of a new
    /// account made: Hermes below its own profiles, omp a name, the others in
    /// Hide's folder, called as the profile is where that can name one that
    /// is free. OpenCode's two servers get a port each.
    #[test]
    fn a_new_account_of_an_agent_with_its_own_sign_in_screen_gets_a_place_and_a_port() {
        let node = Node::new();
        let hermes = if cfg!(windows) {
            node.home().join("AppData").join("Local").join("hermes")
        } else {
            node.home().join(".hermes")
        };
        let taken = hermes.join("profiles").join("work");
        std::fs::create_dir_all(&taken).unwrap();
        let add = |kind: &str, name: &str| {
            node.apply(ProfileOp::Add {
                kind: kind.to_owned(),
                name: name.to_owned(),
                account: None,
                program: None,
                env: Vec::new(),
                default: false,
                shares: false,
                new_account: true,
            })
        };
        let added = |kind: &str, name: &str| {
            let applied = add(kind, name);
            assert_eq!(applied.refused, None, "{applied:?}");
            let id = applied.added.unwrap();
            let list = applied.list.profiles;
            let profile = list.into_iter().find(|profile| profile.id == id).unwrap();
            (id, profile.account.unwrap())
        };
        let folder =
            |below: PathBuf, part: &str| AccountRef::Folder(below.join(part).display().to_string());
        let hides = |kind: &str| hide_kit::layout::accounts(node.home(), kind);

        assert_eq!(added("omp", "Work").1, AccountRef::Name("work".to_owned()));
        assert_eq!(added("pi", "Work").1, folder(hides("pi"), "work"));
        // A name that is no folder's, and one that has a folder already.
        let (id, account) = added("pi", "개인 2");
        assert_eq!(account, folder(hides("pi"), &id.0));
        let (id, account) = added("pi", "con");
        assert_eq!(account, folder(hides("pi"), &id.0), "a device's name");
        // A profile's folder that is gone is still its own.
        std::fs::remove_dir_all(hides("pi").join("work")).unwrap();
        node.apply(ProfileOp::Edit {
            id: node
                .list(false)
                .profiles
                .iter()
                .find(|profile| profile.kind == "pi" && profile.name == "Work")
                .unwrap()
                .id
                .clone(),
            name: "First".to_owned(),
            program: None,
            env: Vec::new(),
        });
        let (id, account) = added("pi", "Work");
        assert_eq!(account, folder(hides("pi"), &id.0));
        let (id, account) = added("hermes", "work");
        assert_eq!(account, folder(taken.parent().unwrap().to_owned(), &id.0));

        let port = |name: &str| {
            let (_, account) = added("opencode", name);
            assert_eq!(account, folder(hides("opencode"), name));
            let file = hides("opencode")
                .join(name)
                .join("config/opencode/service.json");
            let kept: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
            kept["port"].as_u64().unwrap()
        };
        let (one, two) = (port("one"), port("two"));
        assert_ne!(one, two);
        assert!(
            [one, two]
                .iter()
                .all(|port| (20_000..32_000).contains(port))
        );

        // Another agent's account is made by its sign-in in the browser.
        let refused = add("claude-code", "x").refused.unwrap();
        assert_eq!(refused.reason, Some(ProfileReason::AccountUnsupported));
    }

    /// PRD agent-profiles-phase2 D-09: Hide AI's backend of a profile runs
    /// as a start of it would, with its account's variables, its own and its
    /// wrapper; the built-in default runs as the agent always has, and a
    /// profile that cannot start is refused with the start's sentence.
    #[test]
    fn a_hide_ai_backend_of_a_profile_runs_as_a_start_of_it_would() {
        let node = Node::new();
        let wrapper = gateway(&node, "exit 0");
        let added = node.apply(ProfileOp::Add {
            kind: "claude-code".to_owned(),
            name: "gw".to_owned(),
            account: folder("~/accounts/gw/"),
            program: Some(wrapper.display().to_string()),
            env: vec![(
                "ANTHROPIC_BASE_URL".to_owned(),
                "https://gw.example".to_owned(),
            )],
            default: false,
            shares: false,
            new_account: false,
        });
        assert_eq!(added.refused, None, "{added:?}");
        let id = added.added.clone().unwrap();
        let account = format!("{}/", node.home().join("accounts/gw").display());

        assert_eq!(
            ai_run(&node.env, "claude-code", &id).unwrap(),
            hide_ai::ItemRun {
                env: vec![
                    ("CLAUDE_CONFIG_DIR".to_owned(), account),
                    (
                        "ANTHROPIC_BASE_URL".to_owned(),
                        "https://gw.example".to_owned()
                    ),
                ],
                program: Some(hide_ai::Wrapper {
                    file: wrapper,
                    leading: Vec::new(),
                }),
            }
        );
        assert_eq!(
            ai_run(&node.env, "claude-code", &ProfileId::default_profile()).unwrap(),
            hide_ai::ItemRun::default()
        );
        let other = ai_run(&node.env, "codex", &id).unwrap_err();
        assert_eq!(other.message, "the profile gw is not one of codex's");

        assert_eq!(
            node.apply(ProfileOp::Remove { id: id.clone() }).refused,
            None
        );
        let gone = ai_run(&node.env, "claude-code", &id).unwrap_err();
        assert_eq!(gone.code, ErrorCode::NotFound, "{gone:?}");
    }

    /// The node answers a Hide AI model list of one profile by running that
    /// profile's wrapper with its account's and its own variables: the list
    /// is the one the gateway names, which the default account's is not.
    #[cfg(unix)]
    #[test]
    fn a_profiles_model_list_is_answered_by_its_wrapper_in_its_account() {
        let node = Node::new();
        let seen = node.root.join("seen");
        let wrapper = gateway(
            &node,
            &format!(
                "cat > /dev/null\nprintf '%s %s' \"$CLAUDE_CONFIG_DIR\" \"$ANTHROPIC_DEFAULT_OPUS_MODEL\" > '{}'\nprintf '%s\\n' '{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"success\",\"response\":{{\"models\":[{{\"value\":\"default\"}},{{\"value\":\"opus\",\"displayName\":\"'\"$ANTHROPIC_DEFAULT_OPUS_MODEL\"'\"}},{{\"value\":\"sonnet\",\"displayName\":\"'\"$ANTHROPIC_DEFAULT_OPUS_MODEL\"'\"}}]}}}}}}'",
                seen.display()
            ),
        );
        let added = node.apply(ProfileOp::Add {
            kind: "claude-code".to_owned(),
            name: "gw".to_owned(),
            account: folder("~/accounts/gw/"),
            program: Some(wrapper.display().to_string()),
            env: vec![(
                "ANTHROPIC_DEFAULT_OPUS_MODEL".to_owned(),
                "glm-4.6".to_owned(),
            )],
            default: false,
            shares: false,
            new_account: false,
        });
        let id = added.added.clone().unwrap();
        let backend = hide_node_link::ai::BackendSpec {
            instance: 9_001,
            provider: hide_ai::ProviderId::CLAUDE,
            model: "sonnet".to_owned(),
            profile: Some(id),
        };

        let answer: hide_node_link::ai::Logged<hide_ai::ModelCatalog> = serde_json::from_value(
            node.call(Call::AiModels {
                backend: backend.clone(),
            })
            .unwrap(),
        )
        .unwrap();
        node.call(Call::AiRelease { instance: 9_001 }).unwrap();

        assert_eq!(
            answer.value,
            hide_ai::ModelCatalog::Offered(vec![hide_ai::Model {
                label: Some("glm-4.6".to_owned()),
                ..hide_ai::Model::plain("opus")
            }])
        );
        assert_eq!(
            std::fs::read_to_string(&seen).unwrap(),
            format!("{}/ glm-4.6", node.home().join("accounts/gw").display())
        );
    }

    #[test]
    fn a_profile_that_is_gone_another_agents_or_whose_program_is_missing_starts_nothing() {
        let node = Node::new();
        let own = package(&node);
        let missing = node.root.join("no-such-gateway");
        let added = node.apply(ProfileOp::Add {
            kind: "codex".to_owned(),
            name: "gateway".to_owned(),
            account: None,
            program: Some(missing.display().to_string()),
            env: Vec::new(),
            default: false,
            shares: false,
            new_account: false,
        });
        let id = added.added.clone().unwrap();
        let launch = |kind: &str, id: &ProfileId, own: Option<&Path>| {
            launch_beside(&node.env, kind, id, own).unwrap()
        };

        assert_eq!(
            launch("codex", &id, Some(&own)),
            ProfileLaunch::Refused {
                text: format!(
                    "the profile gateway cannot start its program: {} is not a file",
                    missing.display()
                )
            }
        );
        assert_eq!(
            launch("claude-code", &id, Some(&own)),
            ProfileLaunch::Refused {
                text: "the profile gateway is not one of claude-code's".to_owned()
            }
        );
        assert_eq!(
            node.apply(ProfileOp::Remove { id: id.clone() }).refused,
            None
        );
        let gone = node
            .call(Call::ProfileLaunch {
                kind: "codex".to_owned(),
                profile: id,
            })
            .unwrap();
        assert_eq!(
            serde_json::from_value::<ProfileLaunch>(gone).unwrap(),
            ProfileLaunch::Gone
        );
    }

    #[test]
    fn a_node_without_its_hide_cannot_start_a_profiles_agent() {
        let node = Node::new();
        let id = node
            .apply(add("pi", "work", folder("~/accounts/pi/")))
            .added
            .unwrap();
        let unpackaged = node
            .root
            .join(format!("hided{}", std::env::consts::EXE_SUFFIX));

        let refused = launch_beside(&node.env, "pi", &id, Some(&unpackaged)).unwrap();

        assert!(
            matches!(&refused, ProfileLaunch::Refused { text } if text.starts_with("this machine cannot start the profile work: ")),
            "{refused:?}"
        );
    }

    #[test]
    fn a_node_without_a_state_folder_keeps_no_profiles() {
        let node = Node::new();
        let standalone = Env::standalone(node.env.home.clone());

        let refused = handle_in(Call::ProfileList { values: false }, &standalone).unwrap_err();

        assert_eq!(refused.code, ErrorCode::Unsupported);
    }

    /// A profile's sessions are read in its account, found by the account
    /// key its start carries; the default account does not hold them, and
    /// an account the node never registered is refused, whatever folder it
    /// names (PRD agent-profiles B19, B31).
    /// A Claude Code or Codex resume by id alone keeps the default account
    /// only while the profile file, read, keeps no other account for the
    /// agent: a wrapper in the default account adds none, a profile being
    /// removed still keeps its own, and a file that cannot be read answers
    /// nothing rather than the default account.
    #[test]
    fn a_resume_by_id_alone_keeps_the_default_account_only_while_the_file_read_keeps_no_other() {
        use hide_agent_adapter::AccountKey;
        use hide_session::Agent;
        use hide_session::session_account::{SessionAccountRequest, UNPROVEN};

        let node = Node::new();
        let ask = |agent| {
            node.call(Call::SessionAccount {
                request: SessionAccountRequest {
                    agent,
                    reference_kind: "id".to_owned(),
                    reference_value: "019a-session".to_owned(),
                },
            })
        };
        let default = serde_json::to_value(AccountKey::Default).unwrap();
        assert_eq!(ask(Agent::Claude).unwrap(), default, "no profile file");
        let wrapper = node.apply(add("claude-code", "wrapper", None));
        assert_eq!(wrapper.refused, None, "{wrapper:?}");
        assert_eq!(ask(Agent::Claude).unwrap(), default);

        let work = node.apply(add("claude-code", "work", folder("~/accounts/work/")));
        let id = work.added.clone().unwrap();
        assert_eq!(ask(Agent::Claude).unwrap_err().message, UNPROVEN);
        let file = hide_kit::layout::agent_profiles(node.env.state.as_deref().unwrap());
        let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        for profile in kept["profiles"].as_array_mut().unwrap() {
            if profile["id"].as_str() == Some(id.0.as_str()) {
                profile["removing"] = true.into();
            }
        }
        std::fs::write(&file, serde_json::to_vec(&kept).unwrap()).unwrap();
        assert!(
            node.list(false)
                .profiles
                .iter()
                .any(|profile| profile.id == id && profile.removing),
            "the profile is being removed"
        );
        assert_eq!(
            ask(Agent::Claude).unwrap_err().message,
            UNPROVEN,
            "an account being removed is still kept"
        );
        assert_eq!(ask(Agent::Codex).unwrap(), default);

        std::fs::write(&file, "{ not json").unwrap();
        for agent in [Agent::Claude, Agent::Codex] {
            assert_eq!(
                ask(agent).unwrap_err().message,
                hide_session::account::ACCOUNTS_UNSETTLED,
                "{agent:?}"
            );
        }
    }

    /// The node keeps its accounts while a look at the profile file finds
    /// what it found: one that cannot look at the file (a link to itself)
    /// refuses an id-only resume however often it is asked, never reusing
    /// the default it answered while the file was missing, and answers again
    /// once the file can be looked at.
    #[cfg(unix)]
    #[test]
    fn a_profile_file_that_cannot_be_looked_at_never_reuses_the_default_a_missing_one_answered() {
        use hide_agent_adapter::AccountKey;
        use hide_session::Agent;
        use hide_session::session_account::{SessionAccountRequest, UNPROVEN};

        let node = Node::new();
        let ask = || {
            node.call(Call::SessionAccount {
                request: SessionAccountRequest {
                    agent: Agent::Claude,
                    reference_kind: "id".to_owned(),
                    reference_value: "019a-session".to_owned(),
                },
            })
        };
        let default = serde_json::to_value(AccountKey::Default).unwrap();
        let file = hide_kit::layout::agent_profiles(node.env.state.as_deref().unwrap());
        assert_eq!(ask().unwrap(), default, "missing");

        std::os::unix::fs::symlink(&file, &file).unwrap();
        for _ in 0..2 {
            assert_eq!(
                ask().unwrap_err().message,
                hide_session::account::ACCOUNTS_UNSETTLED,
                "a file that cannot be looked at"
            );
        }

        std::fs::remove_file(&file).unwrap();
        assert_eq!(ask().unwrap(), default, "missing again");
        let work = node.apply(add("claude-code", "work", folder("~/accounts/work/")));
        assert_eq!(work.refused, None, "{work:?}");
        assert_eq!(ask().unwrap_err().message, UNPROVEN, "the file read again");
    }

    #[test]
    fn a_profiles_session_is_read_in_its_account_and_an_unregistered_account_is_refused() {
        use hide_agent_adapter::AccountKey;
        use hide_session::label_transcript::{LabelTranscript, LabelTranscriptRequest};

        let node = Node::new();
        let own = package(&node);
        let id = node
            .apply(add("claude-code", "work", folder("~/accounts/work/")))
            .added
            .unwrap();
        let ProfileLaunch::Ready(start) =
            launch_beside(&node.env, "claude", &id, Some(&own)).unwrap()
        else {
            panic!("the profile starts");
        };
        let session = "a1b2c3d4-0000-4000-8000-000000000001";
        let projects = node.home().join("accounts/work/projects/-work-app");
        hide_platform::fs::private::create_dir_all(&projects).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../hide-session/tests/fixtures/adapters/claude-2.1.288/projects/-work-app/{session}.jsonl"
            )),
            projects.join(format!("{session}.jsonl")),
        )
        .unwrap();
        let read = |account: AccountKey| {
            node.call(Call::LabelTranscript {
                request: Box::new(LabelTranscriptRequest {
                    agent: hide_session::Agent::Claude,
                    account,
                    reference_kind: "id".to_owned(),
                    reference_value: session.to_owned(),
                    cwd: Some("/work/app".to_owned()),
                    checkpoint: None,
                    subagents: Default::default(),
                    turns: None,
                    tools: None,
                }),
            })
        };

        let transcript: LabelTranscript =
            serde_json::from_value(read(start.account.clone()).unwrap()).unwrap();
        assert!(
            transcript
                .events
                .iter()
                .any(|event| event.text.contains("요청 보기를 만들어줘")),
            "{transcript:?}"
        );
        assert_eq!(
            read(AccountKey::Default).unwrap_err().code,
            ErrorCode::NotFound,
            "the default account holds no session of the profile's"
        );
        let stranger = AccountKey::Folder(node.home().join("accounts").display().to_string());
        let refused = read(stranger).unwrap_err();
        assert_eq!(refused.code, ErrorCode::OutsideRoot);
        assert_eq!(refused.message, hide_session::account::ACCOUNT_UNREGISTERED);
        let listed = node
            .call(Call::LinkFiles {
                since_unix_ms: 0,
                until_unix_ms: None,
            })
            .unwrap();
        assert!(
            listed.as_array().unwrap().iter().any(|row| row["path"]
                .as_str()
                .is_some_and(|path| Path::new(path).starts_with(&projects))),
            "a listing walks every registered account: {listed}"
        );
    }
}
