//! A device reached with the system `ssh` against a real `sshd` (PRD
//! system-ssh-device-link B1-B3, B6, B9, B12, B14, B22): an alias that
//! connects in a terminal connects the same, what ssh asks reaches the
//! attempt's sign-in and nothing else, and an attempt nobody may be asked
//! for asks nothing. Each attempt stops once the device's start script
//! has answered, at the install, for want of a helper build: the sign-in
//! is what these tests are about, and the full connection is the node
//! contract's and the bootstrap lane's.
//!
//! The default-key and password journeys need a key in this account's
//! `~/.ssh` and a second account with a password, which only a CI runner
//! may have; the lane's workflow provides them and names them in
//! `HIDE_E2E_SSH_DEFAULT_KEY` and `HIDE_E2E_SSH_PASSWORD`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hide_node_link::device::{Answer, Refusal, Secret, SignIn, SignInWait};

/// The row's side of an attempt: answers its questions in order and keeps
/// what it was asked and shown.
#[derive(Default)]
struct Row {
    answers: Mutex<Vec<Answer>>,
    asked: Mutex<Vec<SignInWait>>,
    shown: Mutex<Vec<SignInWait>>,
}

impl Row {
    fn answering(answers: Vec<Answer>) -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(answers.into_iter().rev().collect()),
            ..Self::default()
        })
    }

    fn asked(&self) -> Vec<SignInWait> {
        self.asked.lock().unwrap().clone()
    }
}

impl SignIn for Row {
    fn show(&self, wait: Option<SignInWait>) {
        if let Some(wait) = wait {
            self.shown.lock().unwrap().push(wait);
        }
    }

    fn ask(&self, wait: SignInWait) -> Result<Answer, Refusal> {
        self.asked.lock().unwrap().push(wait);
        self.answers.lock().unwrap().pop().ok_or(Refusal::Cancelled)
    }
}

fn text(answer: &str) -> Answer {
    Answer::Text(Secret::new(answer.to_owned()))
}

#[cfg(unix)]
mod unix {
    use super::*;
    use crate::support::sshd::{Sshd, account};
    use hide_node_link::device::{
        Attempt, Cancel, DeviceConnector, EstablishError, HOST_CONSENT_CONTRACT, HostConsent,
        SshProblem, Wake,
    };

    struct Fixture {
        _root: tempfile::TempDir,
        base: PathBuf,
        sshd: Sshd,
        local: PathBuf,
        packages: PathBuf,
    }

    fn fixture() -> Fixture {
        // Short, so the askpass desk's socket under it fits an address.
        let root = tempfile::Builder::new()
            .prefix("ss")
            .tempdir_in("/tmp")
            .unwrap();
        let base = hide_platform::fs::identity::canonical(root.path()).unwrap();
        let home = base.join("h");
        std::fs::create_dir_all(&home).unwrap();
        let sshd = Sshd::start(
            &base.join("k"),
            &[
                ("HOME".into(), home.clone().into()),
                ("PATH".into(), "/usr/bin:/bin:/usr/sbin:/sbin".into()),
                ("HIDE_STATE_DIR".into(), base.join("st").into()),
            ],
        )
        .unwrap();
        let local = base.join("l");
        std::fs::create_dir_all(local.join(".ssh")).unwrap();
        // A build folder without a helper: the attempt stops at the install.
        let packages = base.join("p");
        std::fs::create_dir(&packages).unwrap();
        Fixture {
            _root: root,
            base,
            sshd,
            local,
            packages,
        }
    }

    impl Fixture {
        /// One attempt on `alias` under `config`, with `row` as its sign-in.
        fn attempt(
            &self,
            config: &str,
            alias: &str,
            wake: Wake,
            row: Arc<Row>,
        ) -> Result<hide_node_link::device::Established, EstablishError> {
            std::fs::write(self.local.join(".ssh/config"), config).unwrap();
            let transport =
                hide_node::ssh::Connector::new(Some(self.packages.clone()), hided::cli::RELEASE)
                    .with_askpass_program(PathBuf::from(env!("CARGO_BIN_EXE_hide")))
                    .transport(&self.local, "system-ssh", alias)
                    .unwrap();
            transport.establish(
                &HostConsent {
                    contract: HOST_CONSENT_CONTRACT,
                    helper_root: "~/helper".to_owned(),
                    cli_dir: None,
                    granted_at_unix_ms: 1,
                    identity: None,
                },
                &[],
                Attempt {
                    wake,
                    sign_in: row,
                    cancel: Cancel::default(),
                    on_close: Box::new(|_| {}),
                },
            )
        }

        /// A key of its own, its passphrase `passphrase`, that the server
        /// takes.
        fn key(&self, name: &str, passphrase: &str) -> PathBuf {
            let key = self.base.join(name);
            let status = std::process::Command::new("/usr/bin/ssh-keygen")
                .args(["-q", "-t", "ed25519", "-C", name, "-N", passphrase, "-f"])
                .arg(&key)
                .status()
                .unwrap();
            assert!(status.success());
            self.sshd.authorize(&key.with_extension("pub")).unwrap();
            key
        }
    }

    /// The device's start script answered: ssh signed in and the shell ran
    /// it, and only the missing helper build stopped the attempt.
    fn reached_the_device(result: Result<hide_node_link::device::Established, EstablishError>) {
        match result {
            Err(EstablishError::Unsupported { reason, .. }) => assert!(
                reason.contains("does not include the device helper"),
                "{reason}"
            ),
            Err(error) => panic!("the attempt did not reach the device: {error}"),
            Ok(_) => panic!("the fixture has no helper to start"),
        }
    }

    /// B2, B22: a ProxyJump alias connects through its jump host as the
    /// terminal would, with one ssh of Hide's and nothing asked.
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn an_alias_behind_a_jump_host_connects_as_in_a_terminal() {
        let fixture = fixture();
        let sshd = &fixture.sshd;
        let target = sshd
            .client_config("target")
            .replace("Host target\n", "Host target\n  ProxyJump jump\n");
        let config = format!("{}{target}", sshd.client_config("jump"));
        let row = Arc::new(Row::default());
        reached_the_device(fixture.attempt(&config, "target", Wake::Allowed, row.clone()));
        assert!(row.asked().is_empty());
        assert_eq!(sshd.accepted(), 2, "the jump host and the device");
    }

    /// B12, B14, D-08: a server ssh has never seen is asked about on the
    /// row with its fingerprint, nothing chosen for the operator; trusted,
    /// OpenSSH records it and the next attempt asks nothing. An attempt
    /// nobody may be asked for stops as needing a sign-in instead.
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn an_unknown_server_is_trusted_on_the_row_and_known_after() {
        let fixture = fixture();
        let sshd = &fixture.sshd;
        let known = fixture.base.join("fresh_known_hosts");
        let config = sshd.client_config("device").replace(
            &sshd.known_hosts.display().to_string(),
            &known.display().to_string(),
        );

        let unattended = Arc::new(Row::default());
        match fixture.attempt(&config, "device", Wake::NotAllowed, unattended.clone()) {
            Err(EstablishError::Ssh(failure)) => {
                assert_eq!(
                    failure.problem,
                    SshProblem::SignInNeeded,
                    "{}",
                    failure.detail
                )
            }
            other => panic!("an unattended attempt went on: {:?}", other.err()),
        }
        // The core's row refuses an unattended attempt's question at once and
        // shows nothing (hide-core `ssh_sign_in`); the attempt then ends ssh.
        assert_eq!(unattended.asked().len(), 1);
        assert!(!known.exists() || std::fs::read_to_string(&known).unwrap().is_empty());

        let row = Row::answering(vec![Answer::Accept]);
        reached_the_device(fixture.attempt(&config, "device", Wake::Allowed, row.clone()));
        let fingerprint = sshd.fingerprint().unwrap();
        assert!(
            matches!(
                row.asked().as_slice(),
                [SignInWait::HostKey { host, fingerprint: shown }]
                    if host.contains("127.0.0.1") && shown == &fingerprint
            ),
            "{:?}",
            row.asked()
        );
        assert!(
            std::fs::read_to_string(&known)
                .unwrap()
                .contains("ssh-ed25519")
        );

        let again = Arc::new(Row::default());
        reached_the_device(fixture.attempt(&config, "device", Wake::Allowed, again.clone()));
        assert!(again.asked().is_empty());
    }

    /// B6, B7, B9, B14, B22: a key's passphrase is asked on the row with the
    /// key's file, again after a wrong answer, and once for the whole
    /// connection; an attempt nobody may be asked for asks nothing.
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn a_keys_passphrase_is_asked_on_the_row_once_per_connection() {
        let fixture = fixture();
        let key = fixture.key("locked", "fixture passphrase");
        let config = fixture.sshd.client_config("device").replace(
            &fixture.sshd.client_key.display().to_string(),
            &key.display().to_string(),
        );

        let unattended = Arc::new(Row::default());
        let refused = fixture.attempt(&config, "device", Wake::NotAllowed, unattended.clone());
        assert!(
            matches!(&refused, Err(EstablishError::Ssh(failure)) if failure.problem == SshProblem::SignInNeeded),
            "{:?}",
            refused.err()
        );
        // The core's row refuses an unattended attempt's question at once and
        // shows nothing (hide-core `ssh_sign_in`); the attempt then ends ssh.
        assert_eq!(unattended.asked().len(), 1);

        let row = Row::answering(vec![text("wrong"), text("fixture passphrase")]);
        reached_the_device(fixture.attempt(&config, "device", Wake::Allowed, row.clone()));
        let asked = row.asked();
        assert_eq!(asked.len(), 2, "{asked:?}");
        for question in &asked {
            assert!(
                matches!(question, SignInWait::Secret { key_file: Some(file), .. } if Path::new(file) == key),
                "{question:?}"
            );
        }
    }

    /// B8, B14: the first question the operator cancels ends the attempt.
    /// ssh gets no answer, so it sends the server nothing the server counts
    /// as a failed sign-in and asks about no second key; the row is asked
    /// once, and ssh is ended and reaped before the attempt returns.
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn a_cancelled_question_ends_the_attempt_before_the_server_counts_a_failure() {
        let fixture = fixture();
        let first = fixture.key("first", "first passphrase");
        let second = fixture.key("second", "second passphrase");
        let config = fixture.sshd.client_config("device").replace(
            &format!("  IdentityFile {}\n", fixture.sshd.client_key.display()),
            &format!(
                "  IdentityFile {}\n  IdentityFile {}\n",
                first.display(),
                second.display()
            ),
        );
        let row = Row::answering(Vec::new());
        let result = fixture.attempt(&config, "device", Wake::Allowed, row.clone());
        assert!(
            matches!(&result, Err(EstablishError::Ssh(failure)) if failure.problem == SshProblem::SignInNeeded),
            "{:?}",
            result.err()
        );
        assert!(
            matches!(row.asked().as_slice(), [SignInWait::Secret { key_file: Some(file), .. }] if Path::new(file) == first),
            "{:?}",
            row.asked()
        );
        let ssh = std::process::Command::new("pgrep")
            .args(["-x", "-P", &std::process::id().to_string(), "ssh"])
            .output()
            .unwrap();
        assert!(
            ssh.stdout.is_empty(),
            "an ssh of the attempt outlived it: {}",
            String::from_utf8_lossy(&ssh.stdout)
        );
        let log = fixture.sshd.log();
        assert!(!log.contains("Failed "), "{log}");
    }

    /// B33, B8, B12, B14, D-06: the core link's and the core move's dial
    /// asks on the screen whose press started it. A dial nobody pressed for
    /// stops as a sign-in needed with nothing shown; the operator's dial
    /// shows the server's fingerprint, a Cancel there ends it as a sign-in
    /// needed, the same connection's next dial asks nobody, and a trust
    /// connects a new press's dial, after which the screen shows nothing
    /// and the server is known.
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn a_core_link_asks_on_its_screen_only_for_the_operator_s_own_dial() {
        use hide_node::ssh::session::{SessionError, SshTarget};
        use hide_node::ssh::upstream::Upstream;
        use hide_node_link::device::SignIn;
        use hided::screen_sign_in::{NotOwner, ScreenSignIn, SignInAnswer};
        use std::time::{Duration, Instant};
        // The screen connections of two windows.
        const A: u64 = 1;
        const B: u64 = 2;

        let fixture = fixture();
        let sshd = &fixture.sshd;
        let known = fixture.base.join("core_known_hosts");
        let config = sshd.client_config("core").replace(
            &sshd.known_hosts.display().to_string(),
            &known.display().to_string(),
        );
        std::fs::write(fixture.local.join(".ssh/config"), config).unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&told);
        let (shows, shown_rx) = std::sync::mpsc::channel();
        let shown_rx = Arc::new(Mutex::new(shown_rx));
        let screen = Arc::new(ScreenSignIn::new(
            "test",
            Box::new(move |shown| {
                heard.lock().unwrap().push(shown.clone());
                let _ = shows.send(shown);
            }),
        ));
        let upstream = |press: Option<Arc<dyn SignIn>>| {
            let upstream = Upstream::new(
                SshTarget::new(&fixture.local, "core")
                    .with_askpass_program(PathBuf::from(env!("CARGO_BIN_EXE_hide"))),
            );
            upstream.may_ask(press);
            upstream
        };
        let pressed_by = |screen_id: u64| Some(screen.lease(screen_id) as Arc<dyn SignIn>);
        let run =
            |upstream: &Upstream| upstream.run(&["true".to_owned()], 1024, Duration::from_secs(30));
        type Then = Box<dyn FnOnce(&ScreenSignIn, u64) + Send>;
        // Waits for the question and hands it to `then`, on the window's side.
        let on_question = |then: Then| {
            let screen = Arc::clone(&screen);
            let shown_rx = Arc::clone(&shown_rx);
            std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(30);
                let shown_rx = shown_rx.lock().unwrap();
                let shown = loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    match shown_rx.recv_timeout(left) {
                        Ok(Some(shown)) => break shown,
                        Ok(None) => {}
                        Err(_) => panic!("nothing was asked"),
                    }
                };
                assert_eq!(shown.owner, A);
                then(&screen, shown.sign_in.question);
                shown.sign_in.wait
            })
        };
        let answer = |reply: serde_json::Value| {
            on_question(Box::new(move |screen, question| {
                let mut payload = reply;
                payload["question"] = question.into();
                let answer: SignInAnswer = serde_json::from_value(payload).unwrap();
                assert_eq!(screen.answer(A, answer.question, answer.reply), Ok(true));
            }))
        };
        let needed = |result: Result<_, SessionError>| match result {
            Err(SessionError::Ssh(failure)) => {
                assert_eq!(
                    failure.problem,
                    SshProblem::SignInNeeded,
                    "{}",
                    failure.detail
                )
            }
            other => panic!("the dial went on: {:?}", other.err()),
        };

        let background = upstream(None);
        needed(run(&background));
        assert_eq!(background.ssh_problem(), Some(SshProblem::SignInNeeded));
        assert!(
            told.lock().unwrap().is_empty(),
            "{:?}",
            told.lock().unwrap()
        );

        // A pressed, B is open: B's answer is refused, A's Cancel ends it.
        let cancelled = on_question(Box::new(|screen, question| {
            let accept = serde_json::from_value(serde_json::json!({"reply": "accept"})).unwrap();
            assert_eq!(screen.answer(B, Some(question), accept), Err(NotOwner));
            let cancel = serde_json::from_value(serde_json::json!({"reply": "cancel"})).unwrap();
            assert_eq!(screen.answer(A, Some(question), cancel), Ok(true));
        }));
        let pressed = upstream(pressed_by(A));
        needed(run(&pressed));
        let fingerprint = sshd.fingerprint().unwrap();
        assert!(
            matches!(cancelled.join().unwrap(), SignInWait::HostKey { fingerprint: shown, .. } if shown == fingerprint)
        );
        assert_eq!(screen.shown(), None);
        // One press is one sign-in: the same connection's next dial, as a
        // core update's after its attach, asks nobody.
        let shown_before = told.lock().unwrap().len();
        needed(run(&pressed));
        assert_eq!(
            told.lock().unwrap().len(),
            shown_before,
            "{:?}",
            told.lock().unwrap()
        );

        // A closes on the question: the dial ends at once, not at the bound.
        let closed = on_question(Box::new(|screen, _| screen.release(A)));
        let started = Instant::now();
        needed(run(&upstream(pressed_by(A))));
        assert!(matches!(closed.join().unwrap(), SignInWait::HostKey { .. }));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(screen.shown(), None);

        // A closes before anything is asked: nothing shows, and the dial
        // ends as a sign-in needed.
        let press = pressed_by(A);
        screen.release(B);
        screen.release(A);
        let shown_before = told.lock().unwrap().len();
        needed(run(&upstream(press)));
        assert_eq!(told.lock().unwrap().len(), shown_before);
        assert!(!known.exists() || std::fs::read_to_string(&known).unwrap().is_empty());

        let trusted = answer(serde_json::json!({"reply": "accept"}));
        let operator = upstream(pressed_by(A));
        let ran = run(&operator).unwrap();
        assert_eq!(ran.status, 0);
        assert!(matches!(
            trusted.join().unwrap(),
            SignInWait::HostKey { .. }
        ));
        assert_eq!(operator.ssh_problem(), None);
        assert_eq!(screen.shown(), None);
        assert!(
            std::fs::read_to_string(&known)
                .unwrap()
                .contains("ssh-ed25519")
        );
        assert_eq!(told.lock().unwrap().last(), Some(&None));
        // A press whose window closed asks nobody, but a sign-in that needs
        // nobody, the key and the now-known server, still connects, as a
        // core move's check whose window went away must.
        let press = pressed_by(A);
        screen.release(A);
        let shown_before = told.lock().unwrap().len();
        assert_eq!(run(&upstream(press)).unwrap().status, 0);
        assert_eq!(told.lock().unwrap().len(), shown_before);
        // The dial after it, as an attach after the update the press signed
        // in for, asks nobody and runs on the session that press opened:
        // with the trust gone it could not dial again without asking.
        std::fs::remove_file(&known).unwrap();
        let shown_before = told.lock().unwrap().len();
        assert_eq!(run(&operator).unwrap().status, 0);
        assert_eq!(told.lock().unwrap().len(), shown_before);
    }

    /// B9: ssh prints only the first 100 bytes of a key's path in its
    /// prompt; the row gets the whole file, the one the alias names.
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn a_long_key_path_reaches_the_row_whole() {
        let fixture = fixture();
        let folder = fixture.base.join("d".repeat(110));
        std::fs::create_dir(&folder).unwrap();
        let key = fixture.key(
            &format!("{}/locked", folder.display()),
            "fixture passphrase",
        );
        assert!(key.as_os_str().len() > 100);
        let config = fixture.sshd.client_config("device").replace(
            &fixture.sshd.client_key.display().to_string(),
            &key.display().to_string(),
        );
        let row = Row::answering(vec![text("fixture passphrase")]);
        reached_the_device(fixture.attempt(&config, "device", Wake::Allowed, row.clone()));
        assert!(
            matches!(row.asked().as_slice(), [SignInWait::Secret { key_file: Some(file), .. }] if Path::new(file) == key),
            "{:?}",
            row.asked()
        );
    }

    /// B26: a cancel ends an attempt whose upload write is blocked at once,
    /// by ending its `ssh`, not at the install's deadline (180 s), and the
    /// attempt has ended only once that `ssh` and every process under it are
    /// reaped. The `ssh` here runs the device's start script in a local
    /// shell that stops reading partway through the upload, as a device
    /// that hangs does.
    #[test]
    fn a_cancel_ends_a_blocked_upload_and_the_attempt_with_its_reaped_ssh() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::Builder::new()
            .prefix("sc")
            .tempdir_in("/tmp")
            .unwrap();
        let base = hide_platform::fs::identity::canonical(root.path()).unwrap();
        let local = base.join("l");
        std::fs::create_dir_all(local.join(".ssh")).unwrap();
        std::fs::write(local.join(".ssh/config"), "").unwrap();
        let packages = base.join("p");
        std::fs::create_dir(&packages).unwrap();
        // Bytes that do not pack, so the link still carries more than the
        // stand-in device reads before it stops.
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let helper: Vec<u8> = (0..8 * 1024 * 1024)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        std::fs::write(packages.join("hided"), helper).unwrap();
        // Every device gets the pane holder beside the helper.
        std::fs::write(packages.join("hide-holder"), b"holder").unwrap();
        let ssh = base.join("ssh");
        std::fs::write(
            &ssh,
            r#"#!/bin/sh
for word; do
  case "$word" in
    -V) echo "OpenSSH_9.6p1, OpenSSL 3.0.13" >&2; exit 0 ;;
    -G) printf 'user %s\nhostname 127.0.0.1\nport 22\n' "$(id -un)"; exit 0 ;;
  esac
done
for last; do :; done
{ dd bs=1 count=65536 2>/dev/null; touch "$0.blocked"; sleep 1000; } | /bin/sh -c "$last"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let blocked = ssh.with_extension("blocked");
        // The attempt's processes: those that name this test's folder, the
        // stand-in `ssh` and its supervisor, and everything under them;
        // other tests run theirs beside it.
        let attempt_tree = {
            let base = base.to_str().unwrap().to_owned();
            move || {
                let mut tree: Vec<u32> = hide_platform::process::descendants(std::process::id())
                    .unwrap()
                    .into_iter()
                    .filter(|pid| {
                        let args = std::process::Command::new("ps")
                            .args(["-o", "args=", "-p", &pid.to_string()])
                            .output()
                            .unwrap();
                        String::from_utf8_lossy(&args.stdout).contains(&base)
                    })
                    .collect();
                for pid in tree.clone() {
                    tree.extend(hide_platform::process::descendants(pid).unwrap());
                }
                tree.sort_unstable();
                tree.dedup();
                tree
            }
        };

        let transport = hide_node::ssh::Connector::new(Some(packages), hided::cli::RELEASE)
            .with_askpass_program(PathBuf::from(env!("CARGO_BIN_EXE_hide")))
            .with_ssh_program(ssh.clone())
            .transport(&local, "system-ssh", "device")
            .unwrap();
        let attempt = Cancel::default();
        let returned = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let canceller = {
            let attempt = attempt.clone();
            let returned = Arc::clone(&returned);
            std::thread::spawn(move || {
                while !blocked.exists() {
                    if returned.load(std::sync::atomic::Ordering::SeqCst) {
                        return None;
                    }
                    std::thread::yield_now();
                }
                // A window for the write to block: nothing reports a write
                // that waits.
                #[allow(clippy::disallowed_methods)]
                std::thread::sleep(std::time::Duration::from_secs(1));
                let tree = attempt_tree();
                attempt.cancel();
                Some((std::time::Instant::now(), tree))
            })
        };
        let result = transport.establish(
            &HostConsent {
                contract: HOST_CONSENT_CONTRACT,
                helper_root: "~/helper".to_owned(),
                cli_dir: None,
                granted_at_unix_ms: 1,
                identity: None,
            },
            &[],
            Attempt {
                wake: Wake::Allowed,
                sign_in: Arc::new(Row::default()),
                cancel: attempt.clone(),
                on_close: Box::new(|_| {}),
            },
        );
        returned.store(true, std::sync::atomic::Ordering::SeqCst);
        let Some((cancelled, tree)) = canceller.join().unwrap() else {
            panic!(
                "the attempt ended before its upload blocked: {:?}",
                result.err()
            );
        };
        assert!(
            cancelled.elapsed() < std::time::Duration::from_secs(20),
            "the attempt went on {:?} after its cancel",
            cancelled.elapsed()
        );
        match result {
            Err(EstablishError::Helper(reason)) => {
                assert!(reason.contains("attempt was ended"), "{reason}")
            }
            other => panic!("the cancelled attempt ended otherwise: {:?}", other.err()),
        }
        assert!(
            attempt.ended(),
            "the attempt returned before its ssh was reaped"
        );
        // The stand-in, its supervisor, the shell that writes and the one
        // that reads.
        assert!(tree.len() >= 4, "{tree:?}");
        let left: Vec<u32> = tree
            .into_iter()
            .filter(|pid| hide_platform::process::is_alive(*pid))
            .collect();
        assert!(
            left.is_empty(),
            "processes of the attempt outlived it: {left:?}"
        );
    }

    /// B1: a key ssh finds by itself in the account's own `~/.ssh`, named
    /// nowhere in the alias, signs in as it does in a terminal.
    #[test]
    #[ignore = "a key in the runner's own ~/.ssh; the remote mailbox lane provides it"]
    fn a_default_key_named_nowhere_signs_in() {
        let Some(public) = std::env::var_os("HIDE_E2E_SSH_DEFAULT_KEY") else {
            panic!("set HIDE_E2E_SSH_DEFAULT_KEY to the default key's public file on a CI runner");
        };
        let fixture = fixture();
        fixture.sshd.authorize(Path::new(&public)).unwrap();
        let config = format!(
            "Host device\n  HostName 127.0.0.1\n  Port {}\n  User {}\n  UserKnownHostsFile {}\n  GlobalKnownHostsFile /dev/null\n",
            fixture.sshd.port,
            account(),
            fixture.sshd.known_hosts.display()
        );
        let row = Arc::new(Row::default());
        reached_the_device(fixture.attempt(&config, "device", Wake::Allowed, row.clone()));
        assert!(row.asked().is_empty());
    }

    /// A restart is ready on its own server's "Server listening" line, not on
    /// the line the first start left in the appended log, and a port another
    /// server took while it was down is named, since a restart cannot choose
    /// another (the client's config is bound to the port).
    #[test]
    #[ignore = "the system's sshd; the remote mailbox lane runs it"]
    fn a_restart_waits_for_its_own_listening_line_and_names_a_lost_port() {
        let fixture = fixture();
        let port = fixture.sshd.port;
        let listening = format!("Server listening on 127.0.0.1 port {port}.");
        fixture.sshd.online(false).unwrap();
        let other_server = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|error| {
            panic!("another process took port {port} between the server's stop and this test's bind: {error}")
        });
        let error = fixture.sshd.online(true).unwrap_err();
        assert!(
            format!("{error:#}").contains("another server holds it"),
            "{error:#}"
        );
        drop(other_server);
        fixture.sshd.online(true).unwrap();
        assert_eq!(
            fixture.sshd.log().matches(&listening).count(),
            2,
            "{}",
            fixture.sshd.log()
        );
    }

    /// B6: a password is answered on the row. The account and its server
    /// are the runner's (`user:password:port`).
    #[test]
    #[ignore = "a password account on the runner; the remote mailbox lane provides it"]
    fn a_password_is_answered_on_the_row() {
        let Some(account) = std::env::var("HIDE_E2E_SSH_PASSWORD").ok() else {
            panic!("set HIDE_E2E_SSH_PASSWORD to user:password:port on a CI runner");
        };
        let mut parts = account.splitn(3, ':');
        let (user, password, port) = (
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap(),
        );
        let fixture = fixture();
        let config = format!(
            "Host device\n  HostName 127.0.0.1\n  Port {port}\n  User {user}\n  PubkeyAuthentication no\n  IdentityAgent none\n  UserKnownHostsFile {}\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking accept-new\n",
            fixture.base.join("password_known_hosts").display()
        );
        let row = Row::answering(vec![text(password)]);
        reached_the_device(fixture.attempt(&config, "device", Wake::Allowed, row.clone()));
        assert!(
            matches!(row.asked().as_slice(), [SignInWait::Secret { prompt, key_file: None }] if prompt.contains("assword")),
            "{:?}",
            row.asked()
        );
    }
}

/// Windows' own OpenSSH hands its question to Hide's askpass and reads the
/// answer back (PRD system-ssh-device-link Risks, B34): `ssh-keygen` asks a
/// key's passphrase through the same `readpass` code `ssh.exe` does, and
/// needs no server, which a Windows runner has none of.
#[cfg(windows)]
#[test]
#[ignore = "the runner's inbox OpenSSH; the windows check lane runs it"]
fn windows_inbox_openssh_asks_through_hides_askpass() {
    let openssh = PathBuf::from(r"C:\Windows\System32\OpenSSH");
    let folder = tempfile::tempdir().unwrap();
    let key = folder.path().join("locked");
    let made = std::process::Command::new(openssh.join("ssh-keygen.exe"))
        .args(["-q", "-t", "ed25519", "-N", "fixture passphrase", "-f"])
        .arg(&key)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let row = Row::answering(vec![text("fixture passphrase")]);
    let desk =
        hide_node::ssh::askpass::Desk::open(&std::env::temp_dir(), row.clone(), None).unwrap();
    let read = std::process::Command::new(openssh.join("ssh-keygen.exe"))
        .args(["-y", "-f"])
        .arg(&key)
        .envs(desk.environment(Path::new(env!("CARGO_BIN_EXE_hide"))))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(read.status.success(), "{read:?}");
    assert!(String::from_utf8_lossy(&read.stdout).starts_with("ssh-ed25519 "));
    assert!(
        matches!(row.asked().as_slice(), [SignInWait::Secret { .. }]),
        "{:?}",
        row.asked()
    );
}
