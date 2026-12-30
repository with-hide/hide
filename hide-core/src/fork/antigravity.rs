//! Which conversation agy's `/fork` made ([`super::typed`]): agy tells its
//! hooks of a conversation only at its next prompt, so the fork is read from
//! agy's own index on the pane's node.

use std::time::{Duration, Instant};

use hide_agent_adapter::AccountKey;
use hide_node_link::protocol::{AntigravityForkMark, Call};

use crate::fork::ForkRequest;
use crate::fork::typed::FORK_WAIT;
use crate::fork::worker::read_past_writes;
use crate::launch::LaunchProfile;

/// How long the node has for one read of the index.
const READ_WAIT: Duration = Duration::from_secs(5);

/// The checkout's conversations in agy's index as they stood before `/fork`,
/// so the fork is the row that was not there: no clock is compared, and the
/// source may move on while agy writes it.
pub(super) struct Index<'a> {
    node: &'a dyn crate::node_access::NodeLink,
    account: AccountKey,
    source: &'a str,
    cwd: &'a str,
    mark: AntigravityForkMark,
}

impl<'a> Index<'a> {
    pub(super) fn before(
        node: &'a dyn crate::node_access::NodeLink,
        request: &'a ForkRequest,
    ) -> Result<Self, String> {
        let (source, cwd) = (
            request.session_id.as_str(),
            request
                .cwd
                .as_deref()
                .ok_or("Session fork has no confirmed checkout")?,
        );
        let account = LaunchProfile::account_of(request.profile.as_ref());
        let mark = read_past_writes(
            node,
            || Call::AntigravityForkMark {
                account: account.clone(),
                source: source.to_owned(),
                cwd: cwd.to_owned(),
            },
            READ_WAIT,
            Instant::now() + FORK_WAIT,
        )
        .map_err(|error| format!("agy's conversation to fork could not be read: {error}"))?;
        Ok(Self {
            node,
            account,
            source,
            cwd,
            mark,
        })
    }

    /// The conversation `/fork` made, once agy wrote it.
    pub(super) fn forked(&self, deadline: Instant) -> Result<Option<String>, String> {
        read_past_writes(
            self.node,
            || Call::AntigravityFork {
                account: self.account.clone(),
                source: self.source.to_owned(),
                cwd: self.cwd.to_owned(),
                mark: self.mark.clone(),
            },
            READ_WAIT,
            deadline,
        )
        .map_err(|error| format!("agy's fork could not be confirmed: {error}"))
    }
}
