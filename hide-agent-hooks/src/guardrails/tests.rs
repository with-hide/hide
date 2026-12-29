//! The guardrails' decisions against real repositories in a private folder:
//! each protection's refused and allowed forms (PRD agent-guardrails B6-B24).

use std::path::{Path, PathBuf};
use std::process::Command;

use hide_agent_adapter::HookDialect;
use hide_shell::Syntax;

use super::payload::{self, ToolCall};
use super::*;

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A repository on `main` with a linked worktree on `feature`, a home with
/// a key, and a policy file naming the repository.
struct Fixture {
    _folder: tempfile::TempDir,
    home: PathBuf,
    repo: PathBuf,
    worktree: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let base = hide_platform::fs::identity::canonical(folder.path()).unwrap();
        let home = base.join("home");
        let repo = base.join("repo");
        let worktree = base.join("repo-feature");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::write(home.join(".ssh/id_ed25519"), "key").unwrap();
        std::fs::write(home.join("notes.txt"), "notes").unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        git(&repo, &["config", "user.email", "fixture@example.invalid"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        for (name, text) in [
            ("a.txt", "a"),
            ("src/lib.rs", "fn main() {}"),
            (".env", "SECRET=1"),
            (".env.local", "SECRET=2"),
            (".env.example", "SECRET="),
            ("server.pem", "pem"),
        ] {
            std::fs::write(repo.join(name), text).unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "seed"]);
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature",
                worktree.to_str().unwrap(),
            ],
        );
        Self {
            _folder: folder,
            home,
            repo,
            worktree,
        }
    }

    fn policy(&self, rules: Rules, base: Option<&str>) {
        write_policy(
            &self.home,
            &Policy::new(vec![ProjectPolicy {
                root: self.repo.to_string_lossy().into_owned(),
                base: base.map(str::to_owned),
                rules,
            }]),
        )
        .unwrap();
    }

    fn decide_in(&self, cwd: &Path, action: Action, dirty: Option<bool>) -> Outcome {
        decide(&self.home, cwd, &action, &move |_, _| dirty)
    }

    fn shell(&self, cwd: &Path, command: &str) -> Option<Rule> {
        self.shell_dirty(cwd, command, Some(false))
    }

    fn shell_dirty(&self, cwd: &Path, command: &str, dirty: Option<bool>) -> Option<Rule> {
        refused(self.decide_in(cwd, posix(command), dirty))
    }

    fn write(&self, cwd: &Path, path: &Path) -> Option<Rule> {
        refused(self.decide_in(
            cwd,
            Action::Write(vec![path.to_string_lossy().into_owned()]),
            Some(false),
        ))
    }

    fn read(&self, cwd: &Path, path: &str) -> Option<Rule> {
        refused(self.decide_in(cwd, Action::Read(vec![path.to_owned()]), Some(false)))
    }
}

/// The shell Codex's and Cursor's shell tool runs: PowerShell on Windows,
/// a POSIX shell elsewhere.
fn windows_powershell() -> Syntax {
    if cfg!(windows) {
        Syntax::PowerShell
    } else {
        Syntax::Posix
    }
}

/// A shell call read as a POSIX shell reads it.
fn posix(command: &str) -> Action {
    shell(command, Syntax::Posix)
}

fn shell(command: &str, syntax: Syntax) -> Action {
    Action::Shell {
        command: command.to_owned(),
        syntax,
    }
}

fn refused(outcome: Outcome) -> Option<Rule> {
    match outcome {
        Outcome::Allow => None,
        Outcome::Refuse(refusal) => Some(refusal.rule),
        Outcome::PolicyUnreadable(failure) => panic!("policy unreadable: {failure:?}"),
    }
}

fn rules(edit: impl FnOnce(&mut Rules)) -> Rules {
    let mut rules = Rules::default();
    edit(&mut rules);
    rules
}

#[test]
fn the_original_checkout_keeps_its_branch() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.worktree_folder = true), Some("main"));
    let repo = &fixture.repo;
    for command in [
        "git checkout feature-2",
        "git checkout -b topic",
        "git switch topic",
        "git switch -c topic",
        "git checkout -",
        "gh pr checkout 12",
        "cd src && git switch topic",
        "FOO=1 git -c core.pager=cat switch topic",
    ] {
        assert_eq!(
            fixture.shell(repo, command),
            Some(Rule::WorktreeFolder),
            "{command}"
        );
    }
    // From the worktree, a command aimed at the original checkout is refused,
    // and its own branch changes are not. A path is quoted as a POSIX shell
    // (Git Bash on Windows) needs it: unquoted, `C:\repo`'s backslashes are
    // escapes there, and the hook reads the words as that shell runs them.
    let aimed = format!("git -C '{}' switch topic", repo.display());
    assert_eq!(
        fixture.shell(&fixture.worktree, &aimed),
        Some(Rule::WorktreeFolder)
    );
    for command in [
        "git switch topic",
        "git checkout -b topic",
        "gh pr checkout 12",
    ] {
        assert_eq!(fixture.shell(&fixture.worktree, command), None, "{command}");
    }
    // A path checkout, a status and moving away first are not branch changes.
    for command in [
        "git checkout -- a.txt",
        "git checkout a.txt",
        "git checkout .",
        "git status",
        "git checkout",
        "git switch --help",
    ] {
        assert_eq!(fixture.shell(repo, command), None, "{command}");
    }
    let away = format!("cd '{}' && git switch topic", fixture.worktree.display());
    assert_eq!(fixture.shell(repo, &away), None);
    // A branch named like a folder is the branch, as Git reads it, and a
    // tree's paths after `--` are paths.
    git(repo, &["branch", "src"]);
    assert_eq!(
        fixture.shell(repo, "git checkout src"),
        Some(Rule::WorktreeFolder)
    );
    for command in [
        "git checkout HEAD -- a.txt",
        "git checkout feature -- src/lib.rs",
    ] {
        assert_eq!(fixture.shell(repo, command), None, "{command}");
    }
    // A command named in another script before it is still read.
    assert_eq!(
        fixture.shell(repo, "./스크립트.sh && 日本語 && git switch topic"),
        Some(Rule::WorktreeFolder)
    );
}

#[test]
fn an_agent_writes_only_in_its_own_checkout() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.worktree_folder = true), Some("main"));
    let (repo, worktree) = (&fixture.repo, &fixture.worktree);
    assert_eq!(
        fixture.write(worktree, &repo.join("src/lib.rs")),
        Some(Rule::WorktreeFolder)
    );
    assert_eq!(
        fixture.write(worktree, &repo.join("src/new/file.rs")),
        Some(Rule::WorktreeFolder),
        "a file that does not exist yet"
    );
    assert_eq!(
        fixture.write(repo, &worktree.join("a.txt")),
        Some(Rule::WorktreeFolder)
    );
    assert_eq!(fixture.write(worktree, &worktree.join("src/lib.rs")), None);
    assert_eq!(
        fixture.write(worktree, Path::new("src/lib.rs")),
        None,
        "relative"
    );
    assert_eq!(
        fixture.write(worktree, &fixture.home.join("notes.txt")),
        None
    );
    let outside = tempfile::tempdir().unwrap();
    assert_eq!(fixture.write(worktree, &outside.path().join("x")), None);
    assert_eq!(
        fixture.read(worktree, &repo.join("a.txt").to_string_lossy()),
        None
    );
}

#[test]
fn the_base_branch_takes_no_writes_commits_or_pushes() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.base_branch = true), Some("main"));
    let (repo, worktree) = (&fixture.repo, &fixture.worktree);
    assert_eq!(
        fixture.write(repo, &repo.join("a.txt")),
        Some(Rule::BaseBranch)
    );
    assert_eq!(
        fixture.write(worktree, &repo.join("a.txt")),
        Some(Rule::BaseBranch),
        "from any checkout"
    );
    assert_eq!(fixture.write(worktree, &worktree.join("a.txt")), None);
    for command in [
        "git commit -m x",
        "git commit --amend --no-edit",
        "git merge feature",
        "git cherry-pick abc",
        "git revert abc",
        "git am patch.mbox",
        "git rebase feature",
        "git merge --ff-only feature",
        "git pull",
        "git push",
        "git push origin",
        "git push origin main",
        "git push origin HEAD",
    ] {
        assert_eq!(
            fixture.shell(repo, command),
            Some(Rule::BaseBranch),
            "{command}"
        );
    }
    for command in [
        "git fetch",
        "git pull --ff-only",
        "git merge --abort",
        "git rebase --abort",
        "git status",
        "git push origin feature",
    ] {
        assert_eq!(fixture.shell(repo, command), None, "{command}");
    }
    for command in [
        "git push origin main",
        "git push origin HEAD:main",
        "git push origin feature:refs/heads/main",
        "git push origin +feature:main",
        "git push --all origin",
        "git push --mirror origin",
        "git push origin --delete main",
        "git push origin :main",
        "git push origin refs/heads/*:refs/heads/*",
    ] {
        assert_eq!(
            fixture.shell(worktree, command),
            Some(Rule::BaseBranch),
            "{command}"
        );
    }
    for command in [
        "git commit -m x",
        "git push",
        "git push -u origin feature",
        "git push origin HEAD",
        "git push origin feature:feature",
        "gh pr merge 12",
    ] {
        assert_eq!(fixture.shell(worktree, command), None, "{command}");
    }
}

#[test]
fn a_changed_base_branch_is_the_one_guarded() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.base_branch = true), Some("feature"));
    assert_eq!(
        fixture.write(&fixture.repo, &fixture.repo.join("a.txt")),
        None
    );
    assert_eq!(
        fixture.shell(&fixture.worktree, "git commit -m x"),
        Some(Rule::BaseBranch)
    );
    // Automatic is what origin/HEAD names, read from the repository's files.
    let origin = fixture.repo.join(".git/refs/remotes/origin");
    std::fs::create_dir_all(&origin).unwrap();
    std::fs::write(origin.join("HEAD"), "ref: refs/remotes/origin/main\n").unwrap();
    fixture.policy(rules(|rules| rules.base_branch = true), None);
    assert_eq!(
        fixture.shell(&fixture.repo, "git commit -m x"),
        Some(Rule::BaseBranch)
    );
    assert_eq!(fixture.shell(&fixture.worktree, "git commit -m x"), None);
    // With no origin/HEAD and no choice, the base cannot be read: refused.
    std::fs::remove_file(origin.join("HEAD")).unwrap();
    let outcome = fixture.decide_in(&fixture.worktree, posix("git commit -m x"), Some(false));
    let Outcome::Refuse(refusal) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(refusal.unread && refusal.reason().contains("base branch"));
    // A repository with no remote names its main worktree's branch, as the
    // worktree reader does (review finding 14).
    std::fs::remove_dir_all(fixture.repo.join(".git/refs/remotes")).unwrap();
    assert_eq!(
        fixture.shell(&fixture.repo, "git commit -m x"),
        Some(Rule::BaseBranch)
    );
    assert_eq!(fixture.shell(&fixture.worktree, "git commit -m x"), None);
}

#[test]
fn merging_a_pull_request_is_refused_only_with_the_option() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.base_branch = true), Some("main"));
    assert_eq!(
        fixture.shell(&fixture.worktree, "gh pr merge 12 --auto"),
        None
    );
    fixture.policy(
        rules(|rules| {
            rules.base_branch = true;
            rules.agent_merge = true;
        }),
        Some("main"),
    );
    for command in [
        "gh pr merge 12 --auto --squash",
        "gh pr merge",
        "gh pr merge --repo o/r 3",
        "gh pr -R o/r merge 12",
        "gh --repo o/r pr merge 12",
    ] {
        assert_eq!(
            fixture.shell(&fixture.worktree, command),
            Some(Rule::AgentMerge),
            "{command}"
        );
    }
    assert_eq!(fixture.shell(&fixture.worktree, "gh pr view 12"), None);
    // The option alone, without the base protection, is not shown or applied.
    fixture.policy(rules(|rules| rules.agent_merge = true), Some("main"));
    assert_eq!(fixture.shell(&fixture.worktree, "gh pr merge 12"), None);
}

/// The calls that merge a change request on either host, each read in both
/// shell syntaxes Hide reads.
const MERGES: &[&str] = &[
    // GitHub.
    "gh pr merge 12",
    "gh -R o/r pr merge 12",
    "gh api -X PUT repos/o/r/pulls/12/merge",
    "gh api --method PUT /repos/o/r/pulls/12/merge -f merge_method=squash",
    "gh api --method=put 'repos/{owner}/{repo}/pulls/12/merge'",
    "gh api -XPUT https://api.github.com/repos/o/r/pulls/12/merge",
    "gh api repos/o/r/pulls/12/merge -X=PUT",
    "gh api -iX PUT repos/o/r/pulls/12/merge",
    // GitLab.
    "glab mr merge 3",
    "glab mr merge",
    "glab mr accept 3",
    "glab mr merge -R group/sub/app 3 --auto-merge=false",
    "glab mr -R group/app merge 3",
    "glab mr merge --repo=group/app 3 -d -s",
    "glab api -X PUT projects/89295207/merge_requests/3/merge",
    "glab api --method PUT projects/:id/merge_requests/3/merge -F auto_merge=true",
    "glab api -XPUT 'projects/group%2Fapp/merge_requests/3/merge?squash=true'",
    "glab mr create --fill --auto-merge",
    "glab mr create -t x --auto-merge=true",
    "glab mr new --fill --auto-merge",
    "git push -o merge_request.auto_merge origin feature",
    "git push -o merge_request.create -o merge_request.merge_when_pipeline_succeeds origin feature",
    "git push --push-option=mr.auto_merge origin feature",
    "git push --push-option merge_request.auto_merge=true",
    "git push -uomerge_request.auto_merge origin feature",
    "git -c push.pushOption=merge_request.auto_merge push origin feature",
    "git config push.pushOption merge_request.auto_merge",
    "git config --add push.pushoption mr.merge_when_pipeline_succeeds",
    // A flag before the command word, which cobra reads as taking the next
    // word, does not hide the command.
    "glab mr --sha abc merge 3",
    "gh pr --match-head-commit abc merge 12",
    "glab -X PUT api projects/1/merge_requests/3/merge",
    "glab mr --auto-merge=true create --fill",
    "glab mr create --auto-merge=false --auto-merge",
    // A push option only the shell knows may arm a merge.
    "git push -o \"$opt\" origin feature",
    "git --config-env=push.pushOption=OPT push origin feature",
    "git --config-env push.pushOption=OPT push",
    "git config --add push.pushOption \"$opt\"",
    // A merge endpoint is refused unless the request is provably a read.
    "gh api repos/o/r/pulls/12/merge -f merge_method=squash",
    "gh api --method POST repos/o/r/pulls/12/merge",
    "gh api -X PUT -X GET repos/o/r/pulls/12/merge",
    "glab api -XPUT --method=GET projects/1/merge_requests/3/merge",
    "glab api -X \"$m\" projects/1/merge_requests/3/merge",
    "glab api projects/1/merge_requests/3/merge --raw-field=squash=true",
    // `git config`'s action is read at its own position; an operand never
    // turns a write into a read.
    "git config push.pushOption merge_request.auto_merge get",
    "git config --replace-all push.pushOption merge_request.auto_merge list",
    "git config set push.pushOption merge_request.auto_merge",
    "git config --global set push.pushOption mr.auto_merge",
    "git config push.pushOption merge_request.auto_merge --unset",
    // A key or value the line does not spell out, beside a merge-capable
    // other half.
    "git config \"$key\" merge_request.auto_merge",
    "git -c \"$key=merge_request.auto_merge\" push origin feature",
    "git -c push.pushOption=\"$value\" push origin feature",
    "git -c \"$setting\" push origin feature",
];

/// The same through a POSIX wrapper's own options, which PowerShell has not.
const WRAPPED_MERGES: &[&str] = &[
    "command -- glab mr merge 3",
    "env -u NAME glab mr merge 3",
    "env -i PATH=/usr/bin gh pr merge 12",
    "exec -a name glab api -X PUT projects/1/merge_requests/3/merge",
    "OPT=merge_request.auto_merge git --config-env=push.pushOption=OPT push origin feature",
    "env -u NAME git push -o merge_request.auto_merge origin feature",
];

/// Calls about change requests that merge nothing.
const NOT_MERGES: &[&str] = &[
    "gh pr view 12",
    "gh pr create --title x --body y",
    "gh api repos/o/r/pulls/12/merge",
    "gh api -X GET repos/o/r/pulls/12/merge",
    "gh api -X PUT repos/o/r/pulls/12",
    "gh api graphql -f query='{ viewer { login } }'",
    "glab mr view 3",
    "glab mr create -t x -d y",
    "glab mr create -t x --auto-merge=false",
    "glab mr new -t x -d y",
    "glab mr update 3 --ready",
    "glab api projects/89295207/merge_requests/3/merge",
    "glab api projects/89295207/merge_requests/3",
    "git push -o merge_request.create -o merge_request.target=main origin feature",
    "git push --push-option=ci.skip origin feature",
    "git config push.pushOption merge_request.create",
    "git commit -m 'merge_request.auto_merge'",
    // An option's value is no option, field or endpoint.
    "glab mr --title merge create -t x",
    "glab mr --yes merge 3",
    "glab mr create -t x -d --auto-merge",
    "glab mr create -t x -yd --auto-merge",
    "glab mr create --auto-merge --auto-merge=false",
    "glab api -X PUT projects/1 -f description=projects/1/merge_requests/3/merge",
    "gh api -X PATCH repos/o/r -f homepage=https://x/pulls/1/merge",
    // A push option given to a command that pushes nothing, or read back.
    "git -c push.pushOption=merge_request.auto_merge status",
    "git config --get-regexp push.pushOption merge_request.auto_merge",
    "git config --unset push.pushOption merge_request.auto_merge",
    "git push -o ci.variable=A=$B origin feature",
    "glab api --method=get projects/1/merge_requests/3/merge",
    "gh api -X HEAD repos/o/r/pulls/12/merge",
    "glab mr create --title 'merge --auto-merge' -d 'projects/1/merge_requests/3/merge'",
    "git config get push.pushOption",
    "git config get --all push.pushOption",
    "git config list",
    "git config unset push.pushOption",
    "git config --unset-all push.pushOption",
    "git config \"$key\"",
    "git config \"$key\" merge_request.create",
    "git -c \"$key=merge_request.create\" push origin feature",
    "git -c \"$key=merge_request.auto_merge\" status",
];

/// POSIX lookups that run nothing.
const POSIX_NOT_MERGES: &[&str] = &["command -v glab mr merge 3", "command -V gh pr merge 12"];

#[test]
fn merging_a_change_request_is_refused_on_either_host_only_with_the_option() {
    let fixture = Fixture::new();
    let worktree = &fixture.worktree;
    let judged = |command: &str, syntax: Syntax| {
        refused(fixture.decide_in(worktree, shell(command, syntax), Some(false)))
    };
    // The base protection alone lets a merge run, as it lets `gh pr merge`.
    fixture.policy(rules(|rules| rules.base_branch = true), Some("main"));
    for syntax in [Syntax::Posix, Syntax::PowerShell] {
        for command in MERGES {
            assert_eq!(judged(command, syntax), None, "{command} ({syntax:?})");
        }
    }
    fixture.policy(
        rules(|rules| {
            rules.base_branch = true;
            rules.agent_merge = true;
        }),
        Some("main"),
    );
    for syntax in [Syntax::Posix, Syntax::PowerShell] {
        for command in MERGES {
            assert_eq!(
                judged(command, syntax),
                Some(Rule::AgentMerge),
                "{command} ({syntax:?})"
            );
        }
        for command in NOT_MERGES {
            assert_eq!(judged(command, syntax), None, "{command} ({syntax:?})");
        }
    }
    for command in POSIX_NOT_MERGES {
        assert_eq!(judged(command, Syntax::Posix), None, "{command}");
    }
    for command in WRAPPED_MERGES {
        assert_eq!(
            judged(command, Syntax::Posix),
            Some(Rule::AgentMerge),
            "{command}"
        );
    }
    // PowerShell finds the program without case or `.exe`, and an assigned
    // command is judged as itself.
    for command in [
        "GLAB.EXE mr merge 3",
        "$r = glab mr accept 3",
        r"Set-Location ..\repo-feature; Git push -o merge_request.auto_merge origin feature",
    ] {
        assert_eq!(
            judged(command, Syntax::PowerShell),
            Some(Rule::AgentMerge),
            "{command}"
        );
    }
    // Every runtime's shell tool brings the call to the same judgment.
    for command in [
        "glab mr merge 3",
        "glab api -X PUT projects/1/merge_requests/3/merge",
        "gh api -X PUT repos/o/r/pulls/12/merge",
        "git push -o merge_request.auto_merge origin feature",
    ] {
        for (runtime, action) in payload::every_runtimes_shell_call(command) {
            assert_eq!(
                refused(fixture.decide_in(worktree, action, Some(false))),
                Some(Rule::AgentMerge),
                "{command} ({runtime})"
            );
        }
    }
    // The refusal names the change request in its host's words.
    let reason = |command: &str| match fixture.decide_in(worktree, posix(command), Some(false)) {
        Outcome::Refuse(refusal) => refusal.reason(),
        other => panic!("{command}: {other:?}"),
    };
    for (command, said) in [
        ("gh pr merge 12", "This call merges a pull request."),
        (
            "gh api -X PUT repos/o/r/pulls/12/merge",
            "This call merges a pull request through GitHub's API.",
        ),
        ("glab mr merge 3", "This call merges a merge request."),
        (
            "glab api -X PUT projects/1/merge_requests/3/merge",
            "This call merges a merge request through GitLab's API.",
        ),
        (
            "glab mr create --auto-merge",
            "This call opens a merge request set to merge by itself (--auto-merge).",
        ),
        (
            "git push -o merge_request.auto_merge",
            "This call pushes with a GitLab push option that sets a merge request to merge by itself.",
        ),
    ] {
        let reason = reason(command);
        assert!(reason.contains(said), "{reason}");
        assert!(
            reason.contains("Block agents from merging pull requests and merge requests"),
            "{reason}"
        );
    }
    // Outside every project, nothing is judged.
    let outside = fixture.home.clone();
    assert_eq!(
        refused(fixture.decide_in(&outside, posix("glab mr merge 3"), Some(false))),
        None
    );
}

#[test]
fn checking_out_a_merge_request_keeps_the_original_checkouts_branch() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.worktree_folder = true), Some("main"));
    let (repo, worktree) = (&fixture.repo, &fixture.worktree);
    for syntax in [Syntax::Posix, Syntax::PowerShell] {
        let judged = |cwd: &Path, command: &str| {
            refused(fixture.decide_in(cwd, shell(command, syntax), Some(false)))
        };
        for command in [
            "glab mr checkout 3",
            "glab mr checkout 3 --branch todo-fix",
            "glab mr -R group/app checkout 3",
            "glab mr --branch fix checkout 3",
            "gh pr checkout 12",
        ] {
            assert_eq!(
                judged(repo, command),
                Some(Rule::WorktreeFolder),
                "{command} ({syntax:?})"
            );
            assert_eq!(judged(worktree, command), None, "{command} ({syntax:?})");
        }
        // `glab mr co` is no alias of checkout in glab: it prints `glab mr`'s
        // help.
        assert_eq!(judged(repo, "glab mr co 3"), None, "{syntax:?}");
        // A flag's value before the command word is no command word.
        assert_eq!(
            judged(repo, "glab mr --title checkout create -t x"),
            None,
            "{syntax:?}"
        );
    }
    assert_eq!(
        refused(fixture.decide_in(repo, posix("command -- glab mr checkout 3"), Some(false))),
        Some(Rule::WorktreeFolder)
    );
    for (runtime, action) in payload::every_runtimes_shell_call("glab mr checkout 3") {
        assert_eq!(
            refused(fixture.decide_in(repo, action, Some(false))),
            Some(Rule::WorktreeFolder),
            "{runtime}"
        );
    }
}

#[test]
fn a_glab_description_is_text_and_not_a_path() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.files = true), Some("main"));
    let repo = &fixture.repo;
    for syntax in [Syntax::Posix, Syntax::PowerShell] {
        let judged =
            |command: &str| refused(fixture.decide_in(repo, shell(command, syntax), Some(false)));
        for command in [
            "glab mr create -t x -d 'rotate server.pem'",
            "glab mr create -t x -yd 'rotate server.pem'",
            "glab mr update 3 -d 'renew api.key and .env'",
            "glab mr create -t x --description 'rotate server.pem'",
            "glab mr create -t x --description='rotate server.pem'",
        ] {
            assert_eq!(judged(command), None, "{command} ({syntax:?})");
        }
        // A bare name is a path wherever it stands, and another program's
        // `-d` takes no text.
        for command in [
            "glab mr create -t x -d server.pem",
            "gh release create v1 -d 'my server.pem'",
        ] {
            assert_eq!(judged(command), Some(Rule::Files), "{command} ({syntax:?})");
        }
    }
}

#[test]
fn risky_git_commands_are_refused_and_their_safe_forms_run() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.git_commands = true), Some("main"));
    let worktree = &fixture.worktree;
    for command in [
        "git push --force origin feature",
        "git push -f origin feature",
        "git push -uf origin feature",
        "git push origin +feature",
        "git push --force --force-with-lease origin feature",
        "git push --no-verify",
        "git commit --no-verify -m x",
        "git commit -nm x",
        "git commit -an -m x",
    ] {
        assert_eq!(
            fixture.shell(worktree, command),
            Some(Rule::GitCommands),
            "{command}"
        );
    }
    for command in [
        "git push --force-with-lease origin feature",
        "git push --force-with-lease=feature:abc origin feature",
        "git push origin feature",
        "git commit -m -n",
        "git commit -m 'skip --no-verify'",
        "git commit -am x",
    ] {
        assert_eq!(fixture.shell(worktree, command), None, "{command}");
    }
    // Discarding is refused only when there is something to lose.
    for command in [
        "git reset --hard",
        "git reset --hard HEAD~1",
        "git checkout -- a.txt",
        "git checkout .",
        "git checkout -f feature",
        "git restore a.txt",
        "git restore --worktree --staged a.txt",
        "git clean -fd",
        "git clean --force",
        "git switch --discard-changes topic",
    ] {
        assert_eq!(
            fixture.shell_dirty(worktree, command, Some(true)),
            Some(Rule::GitCommands),
            "{command}"
        );
        assert_eq!(
            fixture.shell_dirty(worktree, command, Some(false)),
            None,
            "{command}"
        );
    }
    for command in [
        "git reset --soft HEAD~1",
        "git reset a.txt",
        "git restore --staged a.txt",
        "git clean -n",
        "git clean -fn",
        "git stash",
    ] {
        assert_eq!(
            fixture.shell_dirty(worktree, command, Some(true)),
            None,
            "{command}"
        );
    }
    // Untracked files are what `git clean` removes; the other commands are
    // asked about tracked changes only.
    let asked = std::cell::RefCell::new(Vec::new());
    for command in ["git reset --hard", "git restore a.txt", "git clean -f"] {
        decide(&fixture.home, worktree, &posix(command), &|_, untracked| {
            asked.borrow_mut().push((command, untracked));
            Some(false)
        });
    }
    assert_eq!(
        asked.into_inner(),
        [
            ("git reset --hard", false),
            ("git restore a.txt", false),
            ("git clean -f", true)
        ]
    );
    // Words past the files protection's limit leave a later command judged.
    let many = (0..700)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        fixture.shell(
            worktree,
            &format!("git add {many} && git push --force origin feature")
        ),
        Some(Rule::GitCommands)
    );
    // Whether the checkout has changes could not be read: refused.
    let outcome = fixture.decide_in(worktree, posix("git reset --hard"), None);
    assert!(matches!(
        outcome,
        Outcome::Refuse(Refusal {
            rule: Rule::GitCommands,
            unread: true,
            ..
        })
    ));
}

#[test]
fn protected_files_are_refused_to_tools_and_shell_words() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.files = true), None);
    let (repo, worktree) = (&fixture.repo, &fixture.worktree);
    for path in [".env", ".env.local", "server.pem", "sub/new.key"] {
        assert_eq!(fixture.read(repo, path), Some(Rule::Files), "{path}");
    }
    assert_eq!(fixture.read(repo, ".env.example"), None);
    assert_eq!(fixture.read(repo, "a.txt"), None);
    assert_eq!(
        fixture.read(worktree, ".env"),
        Some(Rule::Files),
        "a linked worktree too"
    );
    assert_eq!(
        fixture.read(
            repo,
            &fixture.home.join(".ssh/id_ed25519").to_string_lossy()
        ),
        Some(Rule::Files)
    );
    assert_eq!(fixture.read(repo, "~/.ssh/id_ed25519"), Some(Rule::Files));
    assert_eq!(fixture.read(repo, "~/notes.txt"), None);
    assert_eq!(fixture.write(repo, &repo.join(".env")), Some(Rule::Files));
    for command in [
        "cat .env",
        "cat < .env",
        // A new file named with a space is a path, not prose.
        "cp a.txt 'my cert.pem'",
        "touch 'a b.key'",
        "touch -a 'a b.key'",
        "tee -a 'my cert.pem'",
        "touch -m 'a b.key'",
        "touch -am 'a b.key'",
        "curl -c 'jar x.pem' https://example.invalid",
        // A program whose path has a space is a path, and the rest is read.
        "'/opt/My Tools/rg' x; cat .env",
        "rg -e x 'my api.key'",
        "echo x >> .env.local",
        "docker run --env-file=.env image",
        "cd src && cat ../.env",
        "cat ~/.ssh/id_ed25519",
        "git add .env",
    ] {
        assert_eq!(fixture.shell(repo, command), Some(Rule::Files), "{command}");
    }
    for command in [
        "cat .env.example",
        "cat a.txt 2>&1",
        "echo .env-free",
        "ls",
        // Prose that ends like a protected name is not a path.
        "git commit -m 'remove api.key'",
        "gh pr create --title 'rotate server.pem' --body x",
        "echo 'renew the server.pem'",
        "rg 'load the api.key' src",
        "rg -A 3 'load the api.key' src",
        "awk -F : 'renew the server.pem' notes.txt",
        "python3 -c 'print(1) # server.pem'",
        "rg -F 'load the api.key' src",
        "grep -v 'renew the server.pem' notes.txt",
        "awk -v x=1 'renew the server.pem' notes.txt",
        "git commit --message='rotate server.pem'",
        "git commit -am 'rotate server.pem'",
        "gh pr create --title='renew api.key' --body='x'",
    ] {
        assert_eq!(fixture.shell(repo, command), None, "{command}");
    }
    // A quoted path with a space that is there is still a path.
    std::fs::write(repo.join("my api.key"), "x").unwrap();
    assert_eq!(fixture.shell(repo, "cat 'my api.key'"), Some(Rule::Files));
    assert_eq!(
        fixture.shell(repo, "cd && cat .ssh/id_ed25519"),
        Some(Rule::Files),
        "a bare cd goes home"
    );
    // An example the operator lists stays protected beside `.env.*`.
    let mut listed = rules(|rules| rules.files = true);
    listed.paths = vec![".env.example".into(), ".env.*".into()];
    fixture.policy(listed, None);
    assert_eq!(fixture.read(repo, ".env.example"), Some(Rule::Files));
    assert_eq!(fixture.read(repo, ".env.local"), Some(Rule::Files));
    fixture.policy(rules(|rules| rules.files = true), None);
    // A home path is protected only for an agent in a project that lists it.
    let outside = tempfile::tempdir().unwrap();
    assert_eq!(fixture.read(outside.path(), "~/.ssh/id_ed25519"), None);
}

/// with-hide/hide-private#576: a call PowerShell runs is read as PowerShell
/// reads it, on every system: `\` separates names, a command name is found
/// without case, and `Set-Location` moves where the commands after it run.
/// The same text run by Git Bash is read as POSIX, as Git Bash runs it.
#[test]
fn a_powershell_call_is_judged_as_powershell_reads_it() {
    let fixture = Fixture::new();
    let mut guarded = rules(|rules| rules.files = true);
    guarded.worktree_folder = true;
    guarded.git_commands = true;
    fixture.policy(guarded, Some("main"));
    let (repo, worktree) = (&fixture.repo, &fixture.worktree);
    let powershell = |cwd: &Path, command: &str| {
        refused(fixture.decide_in(cwd, shell(command, Syntax::PowerShell), Some(false)))
    };
    for command in [
        r"Get-Content .\.env",
        r"gc .\.env.local",
        r"Get-Content -Path .\server.pem",
        r"Get-Content ~\.ssh\id_ed25519",
        r"Set-Location src; Get-Content ..\.env",
        r"sl src; type ..\.env",
        r"CD src; cat ..\.env",
        r"Copy-Item a.txt '.\my cert.pem'",
        r"echo x > .\.env.local",
        r"$x = Get-Content .\.env",
        r"if (Test-Path .\.env) { echo yes }",
        // A parameter's value after `-Name:`, and an array's items.
        r"Get-Content -LiteralPath:.\.env",
        r"Get-Content -Path:'.\.env'",
        r"Get-Content a.txt,.env",
        r"Set-Location -LiteralPath:src; Get-Content ..\.env",
    ] {
        assert_eq!(powershell(repo, command), Some(Rule::Files), "{command}");
    }
    for command in [r"Get-Content .\.env.example", r"Get-Content .\a.txt", "ls"] {
        assert_eq!(powershell(repo, command), None, "{command}");
    }
    // Pi's own `powershell` tool, as it hands a call to its extension on
    // Windows (1.9.1, 2026-12-27): the same command by its `bash` is POSIX.
    let pi = |tool: &str, command: &str| {
        let call = serde_json::json!({ "command": command });
        let action = payload::action(HookDialect::Pi, tool, &call).unwrap();
        refused(fixture.decide_in(repo, action, Some(false)))
    };
    let writes = r"Set-Content .\.env KEY=x";
    assert_eq!(pi("powershell", writes), Some(Rule::Files));
    assert_eq!(pi("bash", writes), None);
    // Git Bash reads `.\.env` as `..env`, and `a.txt,.env` as one name,
    // files that are not there.
    assert_eq!(fixture.shell(repo, r"cat .\.env"), None);
    assert_eq!(fixture.shell(repo, "cat a.txt,.env"), None);
    // A comma inside quotes is read as an array's too: more is refused,
    // never less.
    assert_eq!(powershell(repo, "echo 'a,.env'"), Some(Rule::Files));
    for command in [
        r"git -C ..\repo switch topic",
        r"GIT -C ..\repo switch topic",
        r"Set-Location ..\repo; git switch topic",
        r"Push-Location ..\repo; git.exe checkout -b topic",
    ] {
        assert_eq!(
            powershell(worktree, command),
            Some(Rule::WorktreeFolder),
            "{command}"
        );
    }
    assert_eq!(powershell(worktree, "git switch topic"), None);
    for command in [
        "Git push --force origin feature",
        // An assignment runs the command after it.
        "$r = git push --force origin feature",
        "$r=git push --no-verify",
        "$r =git push --force origin feature",
        "[string]$r = git push --force origin feature",
        "$a, $b = git push --force origin feature",
        "[int] $r = git push --force origin feature",
        "$r.x = git push --force origin feature",
        "$h['k'] = git push --force origin feature",
    ] {
        assert_eq!(
            powershell(worktree, command),
            Some(Rule::GitCommands),
            "{command}"
        );
    }
    // A line PowerShell refuses to parse runs, as it does today.
    assert_eq!(powershell(repo, r"Get-Content '.\.env"), None);
}

/// A Windows path as PowerShell writes it, `C:\...`, names the file.
#[cfg(windows)]
#[test]
fn a_powershell_drive_path_names_the_windows_file() {
    let fixture = Fixture::new();
    let mut guarded = rules(|rules| rules.files = true);
    guarded.worktree_folder = true;
    fixture.policy(guarded, Some("main"));
    let native = fixture.repo.to_string_lossy().into_owned();
    let powershell = |cwd: &Path, command: &str| {
        refused(fixture.decide_in(cwd, shell(command, Syntax::PowerShell), Some(false)))
    };
    assert_eq!(
        powershell(&fixture.worktree, &format!(r"Get-Content '{native}\.env'")),
        Some(Rule::Files)
    );
    assert_eq!(
        powershell(
            &fixture.worktree,
            &format!("git -C '{native}' switch topic")
        ),
        Some(Rule::WorktreeFolder)
    );
    assert_eq!(
        powershell(
            &fixture.worktree,
            &format!("Set-Location '{native}'; git switch topic")
        ),
        Some(Rule::WorktreeFolder)
    );
}

#[test]
fn a_path_is_compared_by_the_filesystems_own_rule_for_case() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.files = true), None);
    let ignores_case = !hide_platform::fs::identity::case_sensitive(&fixture.repo).unwrap();
    // `.ENV` is the protected `.env` where the folder ignores case, and
    // another (missing) file where it does not.
    assert_eq!(
        fixture.read(&fixture.repo, ".ENV"),
        ignores_case.then_some(Rule::Files)
    );
    // A stored name in capitals matches its pattern the same way.
    std::fs::write(fixture.repo.join("Key.PEM"), "x").unwrap();
    assert_eq!(
        fixture.read(&fixture.repo, "Key.PEM"),
        ignores_case.then_some(Rule::Files)
    );
}

#[test]
fn a_repository_that_cannot_be_read_refuses_what_needs_it() {
    let fixture = Fixture::new();
    fixture.policy(
        rules(|rules| {
            rules.worktree_folder = true;
            rules.files = true;
        }),
        Some("main"),
    );
    // A nested `.git` the reader refuses, as a submodule's is, belongs to the
    // checkout around it: no lockout, and that checkout's rules hold.
    let nested = fixture.repo.join("vendor");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join(".git"), "gitdir: ../.git/modules/vendor").unwrap();
    std::fs::write(nested.join(".env"), "x").unwrap();
    assert_eq!(fixture.write(&nested, &nested.join("x.rs")), None);
    assert_eq!(fixture.shell(&nested, "git status"), None);
    assert_eq!(fixture.shell(&nested, "ls"), None);
    assert_eq!(fixture.read(&nested, ".env"), Some(Rule::Files));
    assert_eq!(
        fixture.write(&fixture.worktree, &nested.join("x.rs")),
        Some(Rule::WorktreeFolder),
        "a write from another checkout into the one around it"
    );
    // A git command in a clone nested in the checkout works on that clone,
    // which no protection guards, though its files stay the checkout's.
    let clone = fixture.repo.join("clone");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q", "-b", "main"]);
    assert_eq!(fixture.shell(&clone, "git switch -c y"), None);
    assert_eq!(
        fixture.shell(&fixture.repo, "git -C clone switch -c y"),
        None
    );
    assert_eq!(fixture.write(&clone, &clone.join("x.rs")), None);
    std::fs::write(clone.join(".env"), "x").unwrap();
    assert_eq!(fixture.read(&clone, ".env"), Some(Rule::Files));
    // A project whose own repository cannot be read refuses only what a
    // protection needs the repository for.
    let broken = fixture.home.join("broken");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join(".git"), "not a pointer").unwrap();
    std::fs::write(broken.join(".env"), "x").unwrap();
    write_policy(
        &fixture.home,
        &Policy::new(vec![ProjectPolicy {
            root: broken.to_string_lossy().into_owned(),
            base: Some("main".into()),
            rules: rules(|rules| {
                rules.worktree_folder = true;
                rules.files = true;
            }),
        }]),
    )
    .unwrap();
    let outcome = fixture.decide_in(
        &broken,
        Action::Write(vec![broken.join("x.rs").to_string_lossy().into_owned()]),
        Some(false),
    );
    let Outcome::Refuse(refusal) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(refusal.unread, "{refusal:?}");
    assert_eq!(fixture.shell(&broken, "git status"), None);
    assert_eq!(
        fixture.shell(&broken, "git switch main"),
        Some(Rule::WorktreeFolder)
    );
    assert_eq!(fixture.read(&broken, "/etc/hosts"), None);
    assert_eq!(fixture.read(&broken, ".env"), Some(Rule::Files));
    // Outside every project, the same breakage is not Hide's to judge.
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join(".git"), "not a pointer").unwrap();
    assert_eq!(
        fixture.write(outside.path(), &outside.path().join("x")),
        None
    );
}

#[test]
fn nothing_is_refused_with_every_protection_off_or_outside_a_project() {
    let fixture = Fixture::new();
    fixture.policy(Rules::default(), Some("main"));
    assert_eq!(
        fixture.shell(&fixture.repo, "git push --force origin main"),
        None
    );
    assert_eq!(fixture.read(&fixture.repo, ".env"), None);
    fixture.policy(
        rules(|rules| {
            rules.worktree_folder = true;
            rules.base_branch = true;
            rules.git_commands = true;
            rules.files = true;
        }),
        Some("main"),
    );
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(other.path().join(".env"), "x").unwrap();
    for command in [
        "git switch x",
        "git commit -m x",
        "git push -f origin main",
        "cat .env",
    ] {
        assert_eq!(fixture.shell(other.path(), command), None, "{command}");
    }
}

#[test]
fn a_missing_corrupt_or_newer_policy_lets_the_call_run_and_says_why() {
    let fixture = Fixture::new();
    let action = posix("git push --force");
    let decide = || decide(&fixture.home, &fixture.repo, &action, &|_, _| Some(false));
    assert_eq!(decide(), Outcome::PolicyUnreadable(PolicyFailure::Missing));
    std::fs::create_dir_all(policy_path(&fixture.home).parent().unwrap()).unwrap();
    std::fs::write(policy_path(&fixture.home), "{not json").unwrap();
    assert_eq!(decide(), Outcome::PolicyUnreadable(PolicyFailure::Corrupt));
    std::fs::write(policy_path(&fixture.home), r#"{"version":2,"projects":[]}"#).unwrap();
    assert_eq!(decide(), Outcome::PolicyUnreadable(PolicyFailure::Version));
}

#[test]
fn the_reason_names_the_protection_and_what_to_do() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.worktree_folder = true), Some("main"));
    let Outcome::Refuse(refusal) =
        fixture.decide_in(&fixture.repo, posix("git switch topic"), Some(false))
    else {
        panic!("refused")
    };
    let reason = refusal.reason();
    assert!(reason.contains("Guard working folders"), "{reason}");
    assert!(reason.contains("worktree"), "{reason}");
    assert!(reason.contains("Project Settings"), "{reason}");
    assert!(!reason.contains('\u{2014}'), "no em dash");
    // With no base branch to read (a remote, and no origin/HEAD), the reason
    // says who names one and where.
    git(
        &fixture.repo,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/acme/app.git",
        ],
    );
    fixture.policy(rules(|rules| rules.base_branch = true), None);
    let Outcome::Refuse(refusal) =
        fixture.decide_in(&fixture.repo, posix("git commit -m x"), Some(false))
    else {
        panic!("refused")
    };
    let reason = refusal.reason();
    assert!(
        reason.contains("could not read the base branch"),
        "{reason}"
    );
    assert!(
        reason.contains("choose the base branch in Project Settings"),
        "{reason}"
    );
}

#[test]
fn a_path_list_is_saved_only_within_its_limits() {
    assert_eq!(Rules::default().validate(), Ok(()));
    let with = |paths: Vec<String>| Rules {
        paths,
        ..Rules::default()
    };
    assert_eq!(with(Vec::new()).validate(), Ok(()));
    let many: Vec<String> = (0..PATH_LIMIT).map(|index| format!("f{index}")).collect();
    assert_eq!(with(many.clone()).validate(), Ok(()));
    let mut over = many;
    over.push("one-more".into());
    assert_eq!(with(over).validate(), Err(PathRefusal::TooMany));
    assert_eq!(with(vec!["a".repeat(PATH_LENGTH_LIMIT)]).validate(), Ok(()));
    assert_eq!(
        with(vec!["경".repeat(PATH_LENGTH_LIMIT)]).validate(),
        Ok(()),
        "characters, not bytes"
    );
    assert_eq!(
        with(vec!["a".repeat(PATH_LENGTH_LIMIT + 1)]).validate(),
        Err(PathRefusal::TooLong)
    );
    assert_eq!(
        with(vec![".env".into(), ".env".into()]).validate(),
        Err(PathRefusal::Duplicate)
    );
    for invalid in [
        "", " .env", "~", "~user/x", "~/", "!keep", "# note", "[z-a]", "{a,b", "a\nb",
    ] {
        assert_eq!(
            with(vec![invalid.into()]).validate(),
            Err(PathRefusal::Invalid),
            "{invalid:?}"
        );
    }
    for valid in [
        "secrets/",
        "/config/prod.yml",
        "**/*.p12",
        "~/.aws/credentials",
    ] {
        assert_eq!(with(vec![valid.into()]).validate(), Ok(()), "{valid}");
    }
}

#[test]
fn each_runtimes_payload_reads_as_its_action() {
    let call = |payload: &str, dialect| payload::read_hook(payload.as_bytes(), false, dialect);
    let write = |path: &str| Action::Write(vec![path.to_owned()]);
    let read = |path: &str| Action::Read(vec![path.to_owned()]);
    // Claude Code 2.1.300.
    assert_eq!(
        call(
            r#"{"cwd":"/r","hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{"file_path":"/r/a.txt","old_string":"a","new_string":"b"}}"#,
            HookDialect::ClaudeCode
        ),
        Some(ToolCall {
            action: write("/r/a.txt"),
            cwd: Some("/r".into())
        })
    );
    assert_eq!(
        call(
            r#"{"cwd":"/r","tool_name":"NotebookEdit","tool_input":{"notebook_path":"/r/n.ipynb"}}"#,
            HookDialect::ClaudeCode
        )
        .map(|call| call.action),
        Some(write("/r/n.ipynb"))
    );
    assert_eq!(
        call(
            r#"{"cwd":"/r","tool_name":"Read","tool_input":{"file_path":".env"}}"#,
            HookDialect::ClaudeCode
        )
        .map(|call| call.action),
        Some(read(".env"))
    );
    // Codex 0.162.1: the patch names its files.
    assert_eq!(
        call(
            r#"{"cwd":"/r","tool_name":"apply_patch","tool_input":{"command":"*** Begin Patch\n*** Update File: /r/a.txt\n@@\n-a\n+b\n*** Add File: b.txt\n+x\n*** Delete File: c.txt\n*** End Patch"}}"#,
            HookDialect::Codex
        )
        .map(|call| call.action),
        Some(Action::Write(vec!["/r/a.txt".into(), "b.txt".into(), "c.txt".into()]))
    );
    assert_eq!(
        call(
            r#"{"cwd":"/r","tool_name":"Bash","tool_input":{"command":"git status"}}"#,
            HookDialect::Codex
        )
        .map(|call| call.action),
        Some(shell("git status", windows_powershell()))
    );
    // Cursor 2026.10.14: an edit arrives as `Write`; a shell call's empty cwd
    // falls back to the workspace.
    assert_eq!(
        call(
            r#"{"hook_event_name":"preToolUse","tool_name":"Write","tool_input":{"file_path":"/r/c.txt","content":"x"},"workspace_roots":["/r"]}"#,
            HookDialect::Cursor
        ),
        Some(ToolCall {
            action: write("/r/c.txt"),
            cwd: Some("/r".into())
        })
    );
    assert_eq!(
        call(
            r#"{"hook_event_name":"preToolUse","tool_name":"Shell","tool_input":{"command":"git status","cwd":""},"cwd":"","workspace_roots":["/r"]}"#,
            HookDialect::Cursor
        ),
        Some(ToolCall {
            action: shell("git status", windows_powershell()),
            cwd: Some("/r".into())
        })
    );
    // Grok 1.0.52: camelCase keys.
    assert_eq!(
        call(
            r#"{"cwd":"/r","toolName":"read_file","toolInput":{"path":"src/main.rs"}}"#,
            HookDialect::Grok
        )
        .map(|call| call.action),
        Some(read("src/main.rs"))
    );
    assert_eq!(
        call(
            r#"{"cwd":"/r","toolName":"search_replace","toolInput":{"file_path":"a.txt","old_string":"a","new_string":"b"}}"#,
            HookDialect::Grok
        )
        .map(|call| call.action),
        Some(write("a.txt"))
    );
    // Claude Code's PowerShell tool carries the `Bash` tool's fields and runs
    // in PowerShell on every system (with-hide/hide-private#576).
    assert_eq!(
        call(
            r#"{"cwd":"/r","tool_name":"PowerShell","tool_input":{"command":"Get-Content .\\.env"}}"#,
            HookDialect::ClaudeCode
        ),
        Some(ToolCall {
            action: shell(r"Get-Content .\.env", Syntax::PowerShell),
            cwd: Some("/r".into())
        })
    );
    assert_eq!(
        call(
            r#"{"cwd":"/r","tool_name":"Bash","tool_input":{"command":"ls"}}"#,
            HookDialect::ClaudeCode
        )
        .map(|call| call.action),
        Some(posix("ls"))
    );
    // A tool the guardrails do not read, and a payload that is not JSON.
    assert_eq!(
        call(
            r#"{"tool_name":"Grep","tool_input":{"pattern":"x"}}"#,
            HookDialect::ClaudeCode
        ),
        None
    );
    assert_eq!(call("not json", HookDialect::ClaudeCode), None);
}

#[test]
fn the_scripts_tools_read_as_their_actions() {
    let action =
        |tool: &str, args: serde_json::Value| payload::action(HookDialect::Pi, tool, &args);
    // Pi 1.0.4 and omp 18.7.0.
    assert_eq!(
        action(
            "edit",
            serde_json::json!({"path": "/r/a.txt", "oldText": "a", "newText": "b"})
        ),
        Some(Action::Write(vec!["/r/a.txt".into()]))
    );
    assert_eq!(
        action("read", serde_json::json!({"path": ".env"})),
        Some(Action::Read(vec![".env".into()]))
    );
    assert_eq!(
        action(
            "write",
            serde_json::json!({"path": "b.txt", "content": "x"})
        ),
        Some(Action::Write(vec!["b.txt".into()]))
    );
    assert_eq!(
        payload::action(
            HookDialect::Pi,
            "bash",
            &serde_json::json!({"command": "git push"})
        ),
        Some(posix("git push"))
    );
    assert_eq!(action("grep", serde_json::json!({"pattern": "x"})), None);
    // omp 19.4.11 hands an `edit` of one file its path and an `edit` of more
    // its list alone, its patch form the patch text, and `ast_edit` a list
    // that may hold a pattern. A write Hide reads no file from is one all the
    // same.
    let omp = |tool: &str, args: serde_json::Value| payload::action(HookDialect::Omp, tool, &args);
    let two = Some(Action::Write(vec!["a.txt".into(), ".env".into()]));
    for (tool, args) in [
        (
            "edit",
            serde_json::json!({"input": "", "paths": ["a.txt", ".env"]}),
        ),
        (
            "edit",
            serde_json::json!({"input": "*** Update File: a.txt\n*** Update File: .env"}),
        ),
    ] {
        assert_eq!(omp(tool, args), two, "{tool}");
    }
    for (tool, args) in [
        ("edit", serde_json::json!({"input": ""})),
        ("ast_edit", serde_json::json!({"ops": []})),
    ] {
        assert_eq!(omp(tool, args), Some(Action::UnreadWrite), "{tool}");
    }
    // Its two tools that change files they do not name one by one, each by the
    // places it looks in.
    let places = |each: &[&str]| {
        Some(Action::Rewrite(
            each.iter().map(|place| (*place).to_owned()).collect(),
        ))
    };
    assert_eq!(
        omp(
            "ast_edit",
            serde_json::json!({"paths": ["src/**/*.ts", "lib"]})
        ),
        places(&["src/**/*.ts", "lib"])
    );
    for (args, expected) in [
        (
            serde_json::json!({"action": "rename", "file": "src/a.ts", "new_name": "b"}),
            places(&["src"]),
        ),
        (
            serde_json::json!({"action": "rename", "file": "a.ts", "new_name": "b", "apply": false}),
            None,
        ),
        (
            serde_json::json!({"action": "rename_file", "file": "a.ts", "new_name": "../other/b.ts"}),
            places(&[".", "../other"]),
        ),
        (
            serde_json::json!({"action": "code_actions", "file": "src/a.ts", "apply": true}),
            places(&["src"]),
        ),
        (
            serde_json::json!({"action": "code_actions", "file": "src/a.ts"}),
            None,
        ),
        (
            serde_json::json!({"action": "request", "query": "workspace/executeCommand"}),
            places(&["."]),
        ),
        (
            serde_json::json!({"action": "hover", "file": "src/a.ts"}),
            None,
        ),
    ] {
        assert_eq!(omp("lsp", args.clone()), expected, "{args}");
    }
    // `eval` of omp 19.4.11 and omo 5.1.193 runs its text inline in the
    // language it names; a call that lists or stops cells has no text.
    for (language, run) in [
        (Some("py"), "python3 -c"),
        (Some("js"), "node -e"),
        (Some("rb"), "ruby -e"),
        (Some("jl"), "julia -e"),
        (None, "node -e"),
    ] {
        let args = serde_json::json!({"language": language, "code": "f('.env')"});
        let inline = format!("{run} {}", Syntax::Posix.single_quoted("f('.env')"));
        assert_eq!(omp("eval", args), Some(posix(&inline)), "{language:?}");
    }
    assert_eq!(omp("eval", serde_json::json!({"action": "list"})), None);
    // Hermes 1.1.1's `patch`: one file by its path, or a patch text whose
    // file lines it reads loosely.
    let patch =
        |args: serde_json::Value| payload::action(HookDialect::Hermes, "patch", &args).unwrap();
    assert_eq!(
        patch(serde_json::json!({"path": ".env", "old_string": "a", "new_string": "b"})),
        Action::Write(vec![".env".into()])
    );
    let text = "*** Begin Patch\n*** Update File: a.txt\n@@\n-*** x\n***Add  File:b.txt\n+c\n\
                *** Move File: c.txt -> .env\n*** Delete File: d e.txt\r\n*** Move to: f\n***\x1cUpdate File: g\n*** End Patch";
    assert_eq!(
        patch(serde_json::json!({ "patch": text })),
        Action::Write(
            ["a.txt", "b.txt", "c.txt", ".env", "d e.txt", "f", "g"]
                .map(Into::into)
                .into()
        )
    );
    // A write in a shape Hide does not read is judged as one it cannot read.
    // By every agent a script asks for; a command hook's payload still names
    // no file and runs.
    assert_eq!(patch(serde_json::json!({"edits": 1})), Action::UnreadWrite);
    assert_eq!(
        action("edit", serde_json::json!({"edits": 1})),
        Some(Action::UnreadWrite)
    );
    let claude = serde_json::json!({"edits": 1});
    assert_eq!(
        payload::action(HookDialect::ClaudeCode, "Edit", &claude),
        None
    );
}

/// Hermes 1.1.1's tools beside its terminal and its file tools that run a
/// text, type one, or name a file, each read as the plainest call that does
/// the same.
#[test]
fn a_hermes_tool_that_runs_or_names_a_file_is_read_as_the_call_that_does_the_same() {
    let hermes =
        |tool: &str, args: serde_json::Value| payload::action(HookDialect::Hermes, tool, &args);
    let write = |path: &str| Some(Action::Write(vec![path.into()]));
    let read = |path: &str| Some(Action::Read(vec![path.into()]));
    for (tool, args, expected) in [
        (
            "execute_code",
            serde_json::json!({"code": "print('a b')\nx = 1"}),
            Some(posix("python3 -c 'print('\\''a b'\\'')\nx = 1'")),
        ),
        (
            "browser_exec",
            serde_json::json!({"code": "goto(url)", "session": "s"}),
            Some(posix("python3 -c 'goto(url)'")),
        ),
        ("execute_code", serde_json::json!({"reset": true}), None),
        (
            "process_manage",
            serde_json::json!({"action": "submit", "session_id": "p", "data": "git push"}),
            Some(posix("git push")),
        ),
        (
            "process_manage",
            serde_json::json!({"action": "write", "session_id": "p", "data": "cat .env"}),
            Some(posix("cat .env")),
        ),
        (
            "process_manage",
            serde_json::json!({"action": "handoff", "session_id": "p", "data": "git push"}),
            None,
        ),
        (
            "text_to_speech",
            serde_json::json!({"text": "x", "output_path": "out/a.mp3"}),
            write("out/a.mp3"),
        ),
        ("text_to_speech", serde_json::json!({"text": ".env"}), None),
        (
            "vision_analyze",
            serde_json::json!({"image_url": "shots/a.png", "question": "?"}),
            read("shots/a.png"),
        ),
        (
            "video_analyze",
            serde_json::json!({"video_url": "file:///r/a.mp4", "question": "?"}),
            read("/r/a.mp4"),
        ),
        (
            "vision_analyze",
            serde_json::json!({"image_url": "https://example.invalid/.env"}),
            None,
        ),
        (
            "vision_analyze",
            serde_json::json!({"image_url": "data:image/png;base64,AAAA"}),
            None,
        ),
    ] {
        assert_eq!(hermes(tool, args.clone()), expected, "{tool} {args}");
    }
    // A tool is decided on once: judged, or in the list of those that are not.
    let judged = payload::script_tools();
    for named in judged.as_object().unwrap().values() {
        for tool in named["tools"].as_array().unwrap() {
            let tool = tool.as_str().unwrap();
            for unjudged in [
                payload::HERMES_UNJUDGED.as_slice(),
                &payload::PI_UNJUDGED,
                &payload::OMP_UNJUDGED,
                &payload::GJC_UNJUDGED,
                &payload::GJC_READ_AS_ANOTHER,
                &payload::OPENCODE_UNJUDGED,
            ] {
                assert!(!unjudged.contains(&tool), "{tool}");
            }
        }
    }
}

/// gjc opens the file behind a selector, a shorthand or an address, so the
/// default protection of `.env` holds for each of them.
#[test]
fn a_gjc_call_is_judged_by_the_file_it_opens() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.files = true), None);
    let env = fixture.repo.join(".env");
    let judged = |tool: &str, input: serde_json::Value| {
        let action = payload::action(HookDialect::Gjc, tool, &input)?;
        refused(fixture.decide_in(&fixture.repo, action, Some(false)))
    };
    for path in [
        ".env".to_owned(),
        ".env:1-50".to_owned(),
        ".env:raw".to_owned(),
        ".env:raw:1-5".to_owned(),
        ".env:1-5:raw".to_owned(),
        format!("@{}:3", env.display()),
        hide_platform::path::to_file_url(&env.to_string_lossy(), ""),
    ] {
        assert_eq!(
            judged("read", serde_json::json!({ "path": path })),
            Some(Rule::Files),
            "{path}"
        );
    }
    for (tool, input) in [
        ("read", serde_json::json!({"path": "a.txt:1-50"})),
        ("read", serde_json::json!({"path": ".env.example:raw"})),
    ] {
        assert_eq!(judged(tool, input.clone()), None, "{tool} {input}");
    }
}

/// Every agent whose row says its calls are guarded has its shell call and its
/// file write read here, and a protected file is refused in both: a new row
/// with `guard` and no tools in the lists fails this before it guards nothing.
#[test]
fn every_guarded_agents_shell_and_file_tool_are_read_and_refused() {
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.files = true), None);
    let shells = payload::every_runtimes_shell_call("cat .env")
        .into_iter()
        .map(|(runtime, action)| (runtime, Some(action)));
    let writes = payload::every_runtimes_file_write(".env");
    assert_eq!(writes.len(), payload::guarded_rows().count());
    for (runtime, action) in shells.chain(writes) {
        let action = action.unwrap_or_else(|| panic!("{runtime}: no list of the guards holds it"));
        assert_eq!(
            refused(fixture.decide_in(&fixture.repo, action, Some(false))),
            Some(Rule::Files),
            "{runtime}"
        );
    }
}

/// OpenCode 2.6.7's tools, each as its hook hands it on: `patch` names its
/// files in its text, and a worktree that goes takes every file in it, so its
/// folder is judged as a change to them.
#[test]
fn opencodes_tools_are_read_by_the_files_and_folders_they_name() {
    let opencode =
        |tool: &str, args: serde_json::Value| payload::action(HookDialect::OpenCode, tool, &args);
    let one = |path: &str| vec![path.to_owned()];
    for (tool, args, expected) in [
        (
            "edit",
            serde_json::json!({"path": ".env", "oldString": "a", "newString": "b"}),
            Some(Action::Write(one(".env"))),
        ),
        (
            "patch",
            serde_json::json!({"patchText": "*** Begin Patch\n*** Update File: .env\n+x\n*** End Patch"}),
            Some(Action::Write(one(".env"))),
        ),
        (
            "patch",
            serde_json::json!({"text": "?"}),
            Some(Action::UnreadWrite),
        ),
        (
            "read",
            serde_json::json!({"path": ".env"}),
            Some(Action::Read(one(".env"))),
        ),
        (
            "opencode_worktree_remove",
            serde_json::json!({"directory": "/w/one", "force": true}),
            Some(Action::Rewrite(one("/w/one"))),
        ),
        (
            "execute",
            serde_json::json!({"code": "await tools.shell({command: 'cat .env'})"}),
            None,
        ),
        ("subagent", serde_json::json!({"prompt": "read .env"}), None),
    ] {
        assert_eq!(opencode(tool, args.clone()), expected, "{tool} {args}");
    }
    let fixture = Fixture::new();
    let remove = |cwd: &Path, folder: &Path| {
        let args = serde_json::json!({ "directory": folder });
        let action = opencode("opencode_worktree_remove", args).unwrap();
        refused(fixture.decide_in(cwd, action, Some(false)))
    };
    fixture.policy(rules(|rules| rules.worktree_folder = true), None);
    assert_eq!(
        remove(&fixture.repo, &fixture.worktree),
        Some(Rule::WorktreeFolder),
        "another agent's checkout"
    );
    assert_eq!(remove(&fixture.worktree, &fixture.worktree), None);
}

/// A tool that changes the files it finds itself names a folder or a pattern:
/// any protected file may be under it, and which checkout it is in is known.
#[test]
fn a_change_under_a_folder_is_refused_for_its_files_and_judged_by_its_checkout() {
    let fixture = Fixture::new();
    let (repo, worktree) = (&fixture.repo, &fixture.worktree);
    let rewrite = |cwd: &Path, place: &str| {
        refused(fixture.decide_in(cwd, Action::Rewrite(vec![place.to_owned()]), Some(false)))
    };
    let unnamed = [
        "src",
        ".",
        "src/*.rs",
        "**/*.rs",
        "[ab].txt",
        "src/{lib,main}.rs",
    ];
    fixture.policy(rules(|rules| rules.files = true), None);
    for place in unnamed {
        assert_eq!(rewrite(repo, place), Some(Rule::Files), "{place}");
    }
    // One file is a write of it.
    assert_eq!(rewrite(repo, "a.txt"), None);
    assert_eq!(rewrite(repo, ".env"), Some(Rule::Files));

    fixture.policy(rules(|rules| rules.base_branch = true), Some("main"));
    for place in unnamed {
        assert_eq!(rewrite(repo, place), Some(Rule::BaseBranch), "{place}");
        assert_eq!(rewrite(worktree, place), None, "{place}");
    }
    fixture.policy(rules(|rules| rules.worktree_folder = true), None);
    for place in unnamed {
        assert_eq!(rewrite(worktree, place), None, "{place}");
    }
    assert_eq!(
        rewrite(worktree, "../repo/src/**"),
        Some(Rule::WorktreeFolder)
    );
}

/// What a Python text gets from every agent's guards when a shell call runs
/// it inline, and the same from the tools that run one, Hermes's and the
/// `eval` of omp and omo: the guards read
/// the shell's words, not Python, so the text is refused only for naming a
/// file that is there with a protected name, or the Hide global instruction
/// beside its folder (docs/agent-hooks/guards.md, Project guardrails).
#[test]
fn inline_python_is_judged_alike_in_every_agents_shell_and_code_tool() {
    let fixture = Fixture::new();
    let mut guarded = rules(|rules| rules.files = true);
    guarded.base_branch = true;
    guarded.git_commands = true;
    guarded.worktree_folder = true;
    fixture.policy(guarded, Some("main"));
    let named = crate::global_guard::FILE_NAME;
    for (code, project, global) in [
        ("open('.env', 'w').write('x')".to_owned(), None, false),
        (
            "import subprocess; subprocess.run(['git', 'push', 'origin', 'main'])".to_owned(),
            None,
            false,
        ),
        (
            "import os; os.system('open report.html')".to_owned(),
            None,
            false,
        ),
        (
            format!("open('/x/.hide/state/{named}', 'a').write('x')"),
            None,
            true,
        ),
    ] {
        // Quoted for the shell each agent's call runs in.
        let mut calls: Vec<_> = payload::every_runtimes_shell_call("python3")
            .into_iter()
            .map(|(runtime, action)| match action {
                Action::Shell { command, syntax } => {
                    let command = format!("{command} -c {}", syntax.single_quoted(&code));
                    (runtime, shell(&command, syntax))
                }
                other => panic!("{runtime}: {other:?}"),
            })
            .collect();
        for tool in ["execute_code", "browser_exec"] {
            let args = serde_json::json!({ "code": code });
            let action = payload::action(HookDialect::Hermes, tool, &args).unwrap();
            calls.push((tool, action));
        }
        for (runtime, dialect) in [("omo", HookDialect::Pi), ("omp", HookDialect::Omp)] {
            let args = serde_json::json!({ "language": "py", "code": code });
            calls.push((runtime, payload::action(dialect, "eval", &args).unwrap()));
        }
        for (runtime, action) in calls {
            let call = payload::ToolCall {
                action: action.clone(),
                cwd: Some(fixture.repo.clone()),
            };
            assert_eq!(
                refused(fixture.decide_in(&fixture.repo, action, Some(false))),
                project,
                "{runtime}: {code}"
            );
            assert_eq!(
                crate::global_guard::refusal(&fixture.home, &call).is_some(),
                global,
                "{runtime}: {code}"
            );
        }
    }
}

#[test]
fn an_agy_write_cut_before_its_name_is_refused_where_writes_are_guarded() {
    let content = "x".repeat(4096);
    let payload = format!(
        r#"{{"conversationId":"c","toolCall":{{"args":{{"CodeContent":"{content}","TargetFile":"/r/.env"}},"name":"write_to_file"}},"workspacePaths":["/r"]}}"#
    );
    let cut = &payload.as_bytes()[..payload.len() / 2];
    let call = payload::read_hook(cut, true, HookDialect::Antigravity).unwrap();
    assert_eq!(call.action, Action::UnreadWrite);
    let fixture = Fixture::new();
    fixture.policy(rules(|rules| rules.files = true), None);
    assert_eq!(
        refused(fixture.decide_in(&fixture.repo, call.action.clone(), Some(false))),
        Some(Rule::Files)
    );
    fixture.policy(rules(|_| {}), None);
    assert_eq!(
        refused(fixture.decide_in(&fixture.repo, call.action, Some(false))),
        None
    );
    // A cut call with no write content is not judged.
    let view = format!(
        r#"{{"toolCall":{{"args":{{"AbsolutePath":"/r/{content}"}},"name":"view_file"}}}}"#
    );
    assert_eq!(
        payload::read_hook(&view.as_bytes()[..100], true, HookDialect::Antigravity),
        None
    );
}

#[test]
fn a_payload_cut_at_the_limit_still_names_its_file() {
    let content = "x".repeat(4096);
    let payload = format!(
        r#"{{"cwd":"/r","tool_name":"Write","tool_input":{{"file_path":"/r/.env","content":"{content}"}}}}"#
    );
    let cut = &payload.as_bytes()[..payload.len() / 2];
    assert_eq!(
        payload::read_hook(cut, true, HookDialect::ClaudeCode),
        Some(ToolCall {
            action: Action::Write(vec!["/r/.env".into()]),
            cwd: Some("/r".into())
        })
    );
    // A patch cut inside its text names each file whose line arrived whole.
    let patch = format!(
        r#"{{"cwd":"/r","tool_name":"apply_patch","tool_input":{{"command":"*** Begin Patch\n*** Update File: a.txt\n+{content}\n*** Add File: .env\n+{content}\n*** Add File: b.txt\n+x"}}}}"#
    );
    let cut = &patch.as_bytes()[..patch.len() - 2048];
    assert_eq!(
        payload::read_hook(cut, true, HookDialect::Codex).map(|call| call.action),
        Some(Action::Write(vec![".env".into(), "a.txt".into()]))
    );
    let shell = format!(r#"{{"tool_name":"Bash","tool_input":{{"command":"echo {content}"}}}}"#);
    assert_eq!(
        payload::read_hook(&shell.as_bytes()[..100], true, HookDialect::ClaudeCode),
        None,
        "a cut command is not decided on"
    );
}

#[cfg(unix)]
#[test]
fn the_status_read_runs_no_command_the_repository_configures() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let marker = dir.path().join("ran");
    let monitor = dir.path().join("monitor.sh");
    std::fs::write(
        &monitor,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&monitor, std::fs::Permissions::from_mode(0o755)).unwrap();
    git(
        &repo,
        &["config", "core.fsmonitor", monitor.to_str().unwrap()],
    );
    std::fs::write(repo.join("a.txt"), "x").unwrap();
    assert_eq!(git_dirty(&repo, true), Some(true));
    assert!(!marker.exists(), "the repository's fsmonitor ran");
}

#[cfg(windows)]
#[test]
fn a_git_bash_drive_path_names_the_windows_file() {
    let fixture = Fixture::new();
    let mut rules = rules(|rules| rules.files = true);
    rules.worktree_folder = true;
    fixture.policy(rules, Some("main"));
    // `C:\...\repo` as Git Bash spells it: `/c/.../repo`.
    let native = fixture.repo.to_string_lossy().into_owned();
    let (drive, rest) = native.split_once(":\\").unwrap();
    let mounted = format!(
        "/{}/{}",
        drive.to_ascii_lowercase(),
        rest.replace('\\', "/")
    );
    std::fs::write(fixture.repo.join(".env"), "x").unwrap();
    assert_eq!(
        fixture.shell(&fixture.repo, &format!("cat '{mounted}/.env'")),
        Some(Rule::Files)
    );
    assert_eq!(
        fixture.shell(
            &fixture.worktree,
            &format!("git -C '{mounted}' switch topic")
        ),
        Some(Rule::WorktreeFolder)
    );
}
