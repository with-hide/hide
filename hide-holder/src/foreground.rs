//! The program in a pane's foreground, as an agent definition's
//! `executables` recognize it (PRD engine-bundle-3-core-owns D-21): the
//! leader of the terminal's foreground group, or its first member once the
//! leader has ended, when the group is not the pane's own program's, named
//! by its file, or by the script a runtime (node, bun, deno, python) runs.
//! On Windows the platform can name that script's installed npm package,
//! which the core resolves through its agent definitions after the name.
//! The system is asked once per process: a process is
//! known again by its pid and the name the system gives it, which an `exec`
//! changes.

use hide_holder_protocol::{MAX_ARGS, MAX_ARGV_BYTES, Program, Unknown};

/// The last program found, by its pid and the system's name for it.
#[derive(Default)]
pub struct Foreground {
    known: Option<((u32, String), Program)>,
}

impl Foreground {
    /// The program in the foreground of a terminal whose group is `group`,
    /// none while `shell`, the pane's program, holds it, or why the system
    /// could not say, which is never read as the shell holding it.
    ///
    /// It is read each time the pane's facts are, up to 60 times a second
    /// while the program writes, so it asks the system one name in the
    /// usual case: the pane's program leads its own session and group, so
    /// its group is the shell's, and any other group's leader is its
    /// program. Only a group whose leader has ended is listed, which on
    /// Linux reads the whole process table.
    pub fn program(
        &mut self,
        shell: u32,
        group: Result<u32, Unknown>,
        log: &crate::log::Log,
    ) -> Result<Option<Program>, Unread> {
        let group = group.map_err(Unread::Group)?;
        if group == shell {
            return Ok(None);
        }
        let key = match hide_platform::process::name_of(group) {
            Ok(name) => (group, name),
            Err(_) => {
                let mut members = hide_platform::process::group_members(group)
                    .map_err(|error| Unread::Members(error.kind()))?;
                if members.contains(&shell) {
                    return Ok(None);
                }
                members.sort_unstable();
                // A group whose last member ended since the terminal named
                // it is read again with the next facts.
                let pid = *members
                    .first()
                    .ok_or(Unread::Members(std::io::ErrorKind::NotFound))?;
                let name = hide_platform::process::name_of(pid)
                    .map_err(|error| Unread::Name(error.kind()))?;
                (pid, name)
            }
        };
        let pid = key.0;
        if let Some((known, program)) = &self.known
            && *known == key
        {
            return Ok(Some(program.clone()));
        }
        // A failed read still leaves the system's process name and a
        // busy terminal. Report it once for this cached process, without
        // persisting its arguments or a path from them.
        let argv = bounded(match hide_platform::process::argv_of(pid) {
            Ok(argv) => argv,
            Err(error) => {
                log.event(
                    "holder.foreground_arguments_unreadable",
                    &[
                        ("pid", pid.into()),
                        ("error_kind", format!("{:?}", error.kind()).into()),
                    ],
                );
                Vec::new()
            }
        });
        let name = hide_platform::program::name(&key.1, &argv);
        let package = hide_platform::program::package(&key.1, &argv);
        let program = Program {
            pid,
            name,
            package,
            argv,
        };
        self.known = Some((key, program.clone()));
        Ok(Some(program))
    }
}

/// Why the system could not say what holds a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The terminal's foreground group, the system's error when it gave one.
    Group(Unknown),
    /// The members of a group whose leader has ended.
    Members(std::io::ErrorKind),
    /// The name of the group's first member.
    Name(std::io::ErrorKind),
}

impl Unread {
    /// The reason as the holder's log names it.
    pub fn reason(self) -> String {
        match self {
            Self::Group(unknown) => format!("group_{unknown:?}"),
            Self::Members(kind) => format!("members_{kind:?}"),
            Self::Name(kind) => format!("name_{kind:?}"),
        }
    }
}

/// The first [`MAX_ARGS`] arguments that fit in [`MAX_ARGV_BYTES`].
fn bounded(argv: Vec<String>) -> Vec<String> {
    let mut total = 0;
    argv.into_iter()
        .take(MAX_ARGS)
        .take_while(|arg| {
            total += arg.len();
            total <= MAX_ARGV_BYTES
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A terminal whose foreground the system could not name is unread,
    /// never the pane's own program holding it: read as the shell, it would
    /// end the agent the pane runs (Windows reads a console's foreground
    /// from a process table it can fail to read).
    #[test]
    fn a_foreground_the_system_cannot_name_is_unread_not_the_shell() {
        let log = crate::log::Log::open(None, ("pane", "p")).unwrap();
        let mut foreground = Foreground::default();
        for unknown in [Unknown::Unreadable, Unknown::NoGroup] {
            assert_eq!(
                foreground.program(41, Err(unknown), &log),
                Err(Unread::Group(unknown))
            );
        }
        assert_eq!(foreground.program(41, Ok(41), &log), Ok(None));
    }

    #[test]
    fn arguments_keep_the_first_that_fit_their_bounds() {
        let many: Vec<String> = (0..MAX_ARGS + 10).map(|i| i.to_string()).collect();
        assert_eq!(bounded(many).len(), MAX_ARGS);
        let wide = vec!["a".repeat(MAX_ARGV_BYTES - 1), "bb".to_owned()];
        assert_eq!(bounded(wide).len(), 1);
    }
}
