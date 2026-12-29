//! Claude's macOS keychain presence, the part no file rule can describe.
use hide_agent_adapter::{Account, AgentAdapter, AgentId};
use hide_node_link::profiles::ProfileLogin;

/// `None` for any other agent's account, whose sign-in is a file's alone.
pub(super) fn keychain(adapter: &AgentAdapter, account: &Account) -> Option<ProfileLogin> {
    if adapter.key != AgentId::ClaudeCode {
        return None;
    }
    #[cfg(target_os = "macos")]
    match crate::usage::claude_keychain_item(
        &crate::usage::claude_keychain_service(&account.key),
        false,
    ) {
        Ok(Some(_)) => return Some(ProfileLogin::SignedIn),
        Ok(None) => {}
        Err(_) => {
            super::log(account, "keychain_unreadable");
            return Some(ProfileLogin::Unknown);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = account;
    None
}

/// Removes the keychain item of an account in a folder of its own, by the
/// name its folder gives it; never the default account's.
pub(super) fn forget(adapter: &AgentAdapter, account: &Account) -> Result<(), &'static str> {
    if adapter.key != AgentId::ClaudeCode || account.key.is_default() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let service = crate::usage::claude_keychain_service(&account.key);
        match crate::usage::claude_keychain_item(&service, false) {
            Ok(None) => {}
            Ok(Some(_)) => crate::usage::claude_keychain_remove(&service)?,
            Err(_) => return Err("keychain_unreadable"),
        }
    }
    Ok(())
}
