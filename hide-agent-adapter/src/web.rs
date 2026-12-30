//! The generated shell contract is a projection, never another registry.

#[derive(serde::Serialize)]
pub struct WebAdapter {
    pub usage: super::usage::UsageDeclaration,
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub label: &'static str,
    pub picker_label: &'static str,
    #[serde(rename = "agent_cli")]
    pub engine_kind: &'static str,
    pub doc_url: &'static str,
    pub install_url: &'static str,
    pub logo_id: &'static str,
    pub can_start: bool,
    pub can_resume: bool,
    /// Whether Hide can carry the agent's conversation to another account of
    /// it (`[session] carries`).
    pub can_carry: bool,
    /// A new account of it is made by its own sign-in in the browser
    /// (`[account.sign_in]`); the others' are typed in.
    pub can_sign_in: bool,
    /// A new account of it is signed in on its own screen, which Hide opens
    /// in the place it made (`[account.new]`).
    pub new_account: Option<WebNewAccount>,
    /// Whether another account of it can share the operator's rules, skills
    /// and commands with the default one (`[account.shared]`).
    pub can_share: bool,
    /// Reasoning efforts the start command takes; empty means the CLI default only.
    pub efforts: &'static [&'static str],
    /// Whether the start command takes a model.
    pub can_pick_model: bool,
    /// The program a start runs, as Settings › Agents shows its command.
    pub program: &'static str,
    /// The options a start adds for full access (Settings › Agents, 권한),
    /// each as its words with the option's name first, the one that turns
    /// questions off before any that keeps the CLI from stopping to confirm
    /// it: empty for an agent that asks no permission question, absent for
    /// one Hide does not start.
    pub full_access: Option<&'static [&'static [&'static str]]>,
    /// What Settings calls the agent's hook piece: `hook` for a hook entry,
    /// or the agent's own word for a script file
    /// ([`super::PluginDialect::noun`]); absent for an agent Hide writes no
    /// hook for.
    pub hook_kind: Option<&'static str>,
    /// How the agent keeps one account apart from another, which the
    /// profile form's account field follows (PRD agent-profiles D-14, B3):
    /// absent for an agent Hide keeps no profiles for (D-25).
    pub account_by: Option<super::definition::By>,
    /// How the agent's transcript shows the doorbell's line, which the shell
    /// dims; absent for an agent that does not type the line.
    pub bell_echo: Option<WebBellEcho>,
    /// What a running session changes from a session input
    /// (`definition::Switch`): absent for an agent that changes neither its
    /// model nor its effort by a typed line.
    pub switch: Option<WebSwitch>,
    /// Whether the agent's definition names the keys that interrupt its turn
    /// (`[interrupt]`), so a session input offers ■ while it works.
    pub interrupt: bool,
    /// The line the operator runs in a terminal to sign the agent in
    /// (`[sign_in]`); absent for an agent whose definition names none.
    pub sign_in: Option<&'static str>,
    /// Whether the first run shows if the agent is signed in (`[sign_in]
    /// checked`).
    pub sign_in_checked: bool,
}

#[derive(serde::Serialize)]
pub struct WebNewAccount {
    /// What the operator types there to sign in, for an agent that does not
    /// ask by itself.
    pub types: Option<&'static str>,
}

/// The slots of a running session a session input can change, as the
/// agent's `[switch]` names them: each the line Hide types for it, with
/// `{model}` and `{effort}` standing for the values, none for a slot the
/// agent changes only in a menu of its own.
#[derive(serde::Serialize)]
pub struct WebSwitch {
    pub model: Option<&'static str>,
    pub effort: Option<&'static str>,
    /// The efforts the effort line takes, in the agent's order.
    pub efforts: &'static [String],
    /// A model change puts the effort back to the new model's own default.
    pub model_resets_effort: bool,
}

/// The echo of the doorbell's line: `prompt` is what the agent's composer
/// begins with, which the echo repeats before the owl, or nothing for an agent
/// that draws the owl first, and `chrome` what its own output rows begin with.
#[derive(serde::Serialize)]
pub struct WebBellEcho {
    pub prompt: &'static [&'static str],
    pub chrome: &'static [char],
}

pub fn web_contract() -> impl Iterator<Item = WebAdapter> {
    super::ADAPTERS.iter().map(|row| WebAdapter {
        usage: row.usage,
        id: row.id,
        aliases: row.aliases,
        label: row.label,
        picker_label: row.picker_label,
        engine_kind: row.engine_kind,
        doc_url: row.doc_url,
        install_url: row.install_url,
        logo_id: row.logo_id,
        can_start: row.start.is_some(),
        can_resume: row.start.is_some(),
        can_carry: row
            .session
            .is_some_and(|session| session.carries().is_some()),
        can_sign_in: super::definition::builtin_account(row.id)
            .is_some_and(|rule| rule.sign_in.is_some()),
        new_account: super::definition::builtin_account(row.id)
            .and_then(|rule| rule.new_account.as_ref())
            .map(|new| WebNewAccount {
                types: new.types.as_deref(),
            }),
        can_share: super::definition::builtin_account(row.id)
            .is_some_and(|rule| rule.shared.is_some()),
        efforts: row.efforts(),
        can_pick_model: row.start.is_some_and(|start| !start.model.is_empty()),
        program: row.executables[0],
        full_access: row.start.map(|start| start.full_access.options()),
        hook_kind: match row.hook {
            super::HookInstall::Runtime(_) | super::HookInstall::Guidance(_) => Some("hook"),
            super::HookInstall::Plugin(dialect) => Some(dialect.noun()),
            super::HookInstall::None => None,
        },
        account_by: row
            .start
            .and(super::definition::builtin_account(row.id))
            .map(|rule| rule.by),
        bell_echo: row.bell.map(|bell| WebBellEcho {
            prompt: row
                .composer
                .supported()
                .filter(|_| bell.echoes_glyph)
                .map_or(&[], |composer| composer.marker),
            chrome: bell.chrome,
        }),
        switch: super::definition::builtin(row.id)
            .map(|definition| &definition.switch)
            .filter(|switch| switch.model.is_some() || switch.effort.is_some())
            .map(|switch| WebSwitch {
                model: switch.model.as_deref(),
                effort: switch.effort.as_deref(),
                efforts: &switch.efforts,
                model_resets_effort: switch.model_resets_effort,
            }),
        interrupt: super::definition::builtin(row.id)
            .is_some_and(|definition| definition.interrupt.is_some()),
        sign_in: super::definition::builtin(row.id)
            .and_then(|definition| definition.sign_in.as_ref())
            .map(|sign_in| sign_in.run.as_str()),
        sign_in_checked: super::definition::builtin(row.id)
            .and_then(|definition| definition.sign_in.as_ref())
            .is_some_and(|sign_in| sign_in.checked),
    })
}
