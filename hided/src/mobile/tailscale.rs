//! The one Tailscale-aware file. A phone on the same tailnet reaches this
//! daemon directly (mission-127, the direct road): `tailscale serve`
//! publishes the daemon's loopback port at
//! `https://<mac>.<tailnet>.ts.net:<DIRECT_PORT>` with Tailscale's
//! certificate, and the phone opens the same Noise session there that it
//! opens through the relay. Everything that knows the word Tailscale lives
//! here: finding the CLI, reading `status --json`, reading
//! `serve status --json` for who owns a port, and adding or removing the one
//! entry hide recorded.
//!
//! Every command runs as a child process with a deadline, never under a lock
//! the snapshot path takes. A failure keeps the command line and stderr for
//! the `mobile_transport` record; none of it reaches a screen.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use hide_platform::process::{CaptureFailureKind, OwnedChild};
use serde_json::Value;

use super::store::ServeRecord;

/// How long one `tailscale` command may take before it counts as failed.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);

/// Which tailscale CLI to run. Tailscale's serve entries belong to the
/// machine, not to a state folder or a HOME, so only the account's own core
/// looks for the system's CLI: one on the account's state folder
/// (`Env::account_state_folder`, as for the guardrails file) under the
/// account's own home as the system names it
/// (`hide_platform::user_agents::is_account_home`, as for the login agents).
/// Any other core, which is every test and every isolated run, whether it is
/// isolated by HIDE_STATE_DIR or by HOME alone, runs one only when
/// `HIDE_TAILSCALE_BIN` names it.
#[derive(Clone, Debug)]
pub enum CliSource {
    /// `HIDE_TAILSCALE_BIN`, the only path tried; one that does not exist
    /// reads as not installed.
    Pinned(PathBuf),
    /// The account's own core: the CLI where the system's Tailscale app
    /// installs it (`hide_platform::host::tailscale_cli`), then `tailscale`
    /// on `search_path`.
    Account { search_path: Option<String> },
    /// Another state folder with no pin: no Tailscale at all.
    Off,
}

impl CliSource {
    /// The source a core on its state folder, with HOME `home`, uses:
    /// `pinned` when set, the system's when the folder and the home are the
    /// account's own, none otherwise.
    pub fn new(
        pinned: Option<PathBuf>,
        account_state_folder: bool,
        home: &Path,
        search_path: Option<String>,
    ) -> Self {
        match pinned {
            Some(path) => Self::Pinned(path),
            None if account_state_folder && hide_platform::user_agents::is_account_home(home) => {
                Self::Account { search_path }
            }
            None => Self::Off,
        }
    }

    pub fn resolve(&self) -> Option<PathBuf> {
        match self {
            Self::Pinned(path) => path.is_file().then(|| path.clone()),
            Self::Account { search_path } => {
                if let Ok(installed) = hide_platform::host::tailscale_cli()
                    && installed.is_file()
                {
                    return Some(installed);
                }
                search_path
                    .as_deref()
                    .and_then(|path| {
                        hide_platform::programs::Program::find(path.as_ref(), "tailscale")
                    })
                    .map(hide_platform::programs::Program::into_path)
            }
            Self::Off => None,
        }
    }
}

/// A command that did not succeed: what ran, and what it said.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandFailure {
    pub command: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

impl CommandFailure {
    pub fn message(&self) -> String {
        let stderr = self.stderr.trim();
        if stderr.is_empty() {
            match self.exit_code {
                Some(code) => format!("`{}` exited with {code}", self.command),
                None => format!("`{}` did not finish", self.command),
            }
        } else {
            stderr.lines().next().unwrap_or(stderr).to_owned()
        }
    }
}

/// The most one command may print. A child that writes without end must not
/// grow hided (engineering rule 15), and `capture_until` takes no more than
/// 1 MiB; an answer past it is a failure, never a cut one. The one answer that
/// could follow the size of the tailnet is `status --json`, which lists every
/// peer at about 1.2 KB each (34 KB on a tailnet of 27 peers, a bound reached
/// at some 900), so `status` is read without the peers (`--peers=false`): the
/// same fields hided reads, 3 KB, whatever the tailnet's size.
const OUTPUT_LIMIT: usize = hide_platform::process::MAX_CAPTURE_BYTES;

/// Runs one `tailscale` command and returns what it printed. The answer is
/// read when the command has exited and its tree has ended, not when its
/// pipes close (`OwnedChild::capture_until`): on macOS the standard library
/// makes a pipe and marks it close-on-exec in two calls, a child another
/// thread starts between them keeps the write end for as long as it lives,
/// and waiting for the pipe's end then ran to `COMMAND_TIMEOUT` for a command
/// that had exited in milliseconds (docs/ARCHITECTURE.md, The platform layer;
/// with-hide/hide-private#524).
async fn run(program: &Path, args: &[&str]) -> Result<Vec<u8>, CommandFailure> {
    let command = command_line(args);
    let mut process = std::process::Command::new(program);
    process
        .args(args)
        // The macOS app's executable is both the app and its CLI, and it acts
        // as the CLI only when its environment looks like a terminal (`SHLVL`,
        // `TERM`, `TERM_PROGRAM` or `PS1`). hided has none of them, so every
        // command started the app and waited out its deadline. Tailscale's
        // documented switch for a script, "Using the Tailscale CLI", macOS, at
        // https://tailscale.com/kb/1080/cli: "you can force your script to run
        // Tailscale as a CLI by setting the environment variable
        // `TAILSCALE_BE_CLI=1`". The plain `tailscale` CLI on Linux and
        // Windows does not read it.
        .env("TAILSCALE_BE_CLI", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The blocking task owns the child: it ends the child's tree on every way
    // out, and the deadline bounds it even if this future is dropped first.
    let named = command.clone();
    tokio::task::spawn_blocking(move || capture(process, &command))
        .await
        .unwrap_or_else(|error| Err(failure(&named, error.to_string(), None)))
}

fn capture(mut process: std::process::Command, command: &str) -> Result<Vec<u8>, CommandFailure> {
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    let mut child = OwnedChild::spawn(&mut process)
        .map_err(|error| failure(command, error.to_string(), None))?;
    let output = child
        .capture_until(deadline, OUTPUT_LIMIT)
        .map_err(|error| match error.kind {
            CaptureFailureKind::Deadline => failure(
                command,
                format!("timed out after {}s", COMMAND_TIMEOUT.as_secs()),
                None,
            ),
            _ => failure(command, error.to_string(), None),
        })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failure(
            command,
            String::from_utf8_lossy(&output.stderr).into_owned(),
            output.status.code(),
        ))
    }
}

fn command_line(args: &[&str]) -> String {
    format!("tailscale {}", args.join(" "))
}

fn failure(command: &str, stderr: String, exit_code: Option<i32>) -> CommandFailure {
    CommandFailure {
        command: command.to_owned(),
        stderr,
        exit_code,
    }
}

/// What `tailscale status --json --peers=false` says about this Mac.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Status {
    pub logged_in: bool,
    /// The machine's name in the tailnet.
    pub host_name: Option<String>,
    /// `mac.tailnet.ts.net`, without the trailing dot.
    pub dns_name: Option<String>,
    pub magic_dns: bool,
    /// HTTPS certificates are available for this Mac's name.
    pub https: bool,
}

pub fn parse_status(bytes: &[u8]) -> Result<Status, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let logged_in = value.get("BackendState").and_then(Value::as_str) == Some("Running");
    let own = value.get("Self");
    let dns_name = own
        .and_then(|own| own.get("DNSName"))
        .and_then(Value::as_str)
        .map(|name| name.trim_end_matches('.').to_owned())
        .filter(|name| !name.is_empty());
    let host_name = own
        .and_then(|own| own.get("HostName"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|name| !name.is_empty());
    let magic_dns = value
        .pointer("/CurrentTailnet/MagicDNSEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let https = match (
        &dns_name,
        value.get("CertDomains").and_then(Value::as_array),
    ) {
        (Some(name), Some(domains)) => domains
            .iter()
            .filter_map(Value::as_str)
            .any(|domain| domain.trim_end_matches('.') == name),
        _ => false,
    };
    Ok(Status {
        logged_in,
        host_name,
        dns_name,
        magic_dns,
        https,
    })
}

/// The status command: without the peers (`--peers=false`), which hided never
/// reads and which are what make the full answer grow with the tailnet.
const STATUS: &[&str] = &["status", "--json", "--peers=false"];

pub async fn status(program: &Path) -> Result<Status, CommandFailure> {
    let bytes = run(program, STATUS).await?;
    parse_status(&bytes).map_err(|message| CommandFailure {
        command: command_line(STATUS),
        stderr: format!("unreadable answer: {message}"),
        exit_code: Some(0),
    })
}

impl Status {
    /// The tailnet name a phone can reach this machine at over HTTPS, when
    /// Tailscale runs and is signed in, MagicDNS answers the name and the
    /// tailnet's certificates cover it (`CertDomains`): without all of them
    /// `tailscale serve` cannot open the direct door (it prints an enable link
    /// and serves nothing), so the relay alone carries the phones.
    pub fn door_name(&self) -> Option<&str> {
        self.dns_name
            .as_deref()
            .filter(|_| self.logged_in && self.magic_dns && self.https)
    }
}

/// Who holds HTTPS port `https_port` of this machine's tailnet name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ownership {
    /// Nothing is served there.
    Free,
    /// Only the entry hide recorded, proxying to the daemon's `port`.
    Ours { port: u16 },
    /// Only one entry, in the shape hide adds (the `/` handler on this name's
    /// port proxying to a loopback `port`), that the record does not name:
    /// hide's own from a daemon whose record is gone, or someone's, which
    /// the door tells apart by whether anything listens on `port`.
    Unclaimed { port: u16 },
    /// Something hide did not add; `target` names it for the diagnostic.
    /// `ours_too` is set when hide's recorded entry sits beside it.
    Foreign { target: String, ours_too: bool },
}

/// The proxy target hide gives `tailscale serve` for a daemon port.
pub fn proxy_target(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// The daemon port of a proxy target in the shape [`proxy_target`] writes.
fn loopback_port(target: &str) -> Option<u16> {
    target.strip_prefix("http://127.0.0.1:")?.parse().ok()
}

/// Reads `serve status --json` for HTTPS port `https_port` of `dns_name`:
/// hide's entry is the `/` handler proxying to the recorded daemon port on
/// the recorded HTTPS port; anything else there, and a raw TCP forward on
/// that port, belongs to someone else. Other ports are not read, so a
/// person's own serve entries elsewhere never stop the door.
pub fn ownership(
    serve: &Value,
    dns_name: &str,
    https_port: u16,
    record: Option<&ServeRecord>,
) -> Result<Ownership, String> {
    if !serve.is_object() {
        return Err("serve status is not a JSON object".to_owned());
    }
    let recorded_port = record
        .filter(|record| record.dns_name == dns_name && record.https_port == https_port)
        .map(|record| record.port);
    let mut ours = None;
    let mut foreign = Vec::new();
    // The loopback port of each foreign `/` handler on this very name, in
    // hide's own shape, beside the list it is in.
    let mut unclaimed = Vec::new();
    let host = format!("{dns_name}:{https_port}");
    let suffix = format!(":{https_port}");
    if let Some(web) = serve.get("Web").and_then(Value::as_object) {
        for (key, entry) in web {
            if key != &host && !key.ends_with(&suffix) {
                continue;
            }
            let handlers = entry.get("Handlers").and_then(Value::as_object);
            for (path, handler) in handlers.into_iter().flatten() {
                let proxy = handler.get("Proxy").and_then(Value::as_str);
                let is_ours = key == &host
                    && path == "/"
                    && recorded_port.is_some_and(|port| proxy == Some(proxy_target(port).as_str()));
                if is_ours {
                    ours = recorded_port;
                } else {
                    if key == &host && path == "/" {
                        unclaimed.push(proxy.and_then(loopback_port));
                    } else {
                        unclaimed.push(None);
                    }
                    let target = proxy
                        .map(str::to_owned)
                        .or_else(|| {
                            handler
                                .get("Path")
                                .and_then(Value::as_str)
                                .map(|path| format!("files at {path}"))
                        })
                        .or_else(|| handler.get("Text").map(|_| "a text response".to_owned()))
                        .unwrap_or_else(|| "another handler".to_owned());
                    foreign.push(format!("https://{key}{path} → {target}"));
                }
            }
        }
    }
    if let Some(tcp) = serve.pointer(&format!("/TCP/{https_port}"))
        && tcp.get("HTTPS").and_then(Value::as_bool) != Some(true)
    {
        let target = tcp
            .get("TCPForward")
            .and_then(Value::as_str)
            .unwrap_or("a TCP forward");
        foreign.push(format!("tcp :{https_port} → {target}"));
        unclaimed.push(None);
    }
    if let ([_], [Some(port)], None) = (foreign.as_slice(), unclaimed.as_slice(), ours) {
        return Ok(Ownership::Unclaimed { port: *port });
    }
    Ok(match (foreign.first(), ours) {
        (Some(first), ours) => Ownership::Foreign {
            target: first.clone(),
            ours_too: ours.is_some(),
        },
        (None, Some(port)) => Ownership::Ours { port },
        (None, None) => Ownership::Free,
    })
}

pub async fn serve_status(program: &Path) -> Result<Value, CommandFailure> {
    let bytes = run(program, &["serve", "status", "--json"]).await?;
    // An empty configuration may print nothing at all.
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Object(Default::default()));
    }
    serde_json::from_slice(&bytes).map_err(|error| CommandFailure {
        command: "tailscale serve status --json".to_owned(),
        stderr: format!("unreadable answer: {error}"),
        exit_code: Some(0),
    })
}

/// Serves the daemon's loopback `port` at `https://<name>:<https_port>/` in
/// the background. Tailscale's control lets Funnel use only 443, 8443 and
/// 10000, so an entry on the direct door's port is never public.
pub async fn serve_add(program: &Path, https_port: u16, port: u16) -> Result<(), CommandFailure> {
    let target = proxy_target(port);
    let https = format!("--https={https_port}");
    run(
        program,
        &["serve", "--bg", "--yes", https.as_str(), target.as_str()],
    )
    .await
    .map(|_| ())
}

/// Removes the `/` handler on HTTPS port `https_port`, which is hide's entry:
/// called only after `ownership` found hide's recorded entry there.
pub async fn serve_remove(program: &Path, https_port: u16) -> Result<(), CommandFailure> {
    let https = format!("--https={https_port}");
    run(
        program,
        &["serve", "--yes", https.as_str(), "--set-path=/", "off"],
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn record(https_port: u16, port: u16) -> ServeRecord {
        ServeRecord {
            dns_name: "mac.tailnet.ts.net".into(),
            https_port,
            port,
            added_at: 1,
        }
    }

    #[test]
    fn status_reads_login_name_and_https_into_the_door_name() {
        let ready = json!({
            "BackendState": "Running",
            "Self": {"DNSName": "mac.tailnet.ts.net.", "HostName": "mac"},
            "CurrentTailnet": {"MagicDNSEnabled": true},
            "CertDomains": ["mac.tailnet.ts.net"],
        });
        let status = parse_status(ready.to_string().as_bytes()).unwrap();
        assert!(status.logged_in && status.https && status.magic_dns);
        assert_eq!(status.door_name(), Some("mac.tailnet.ts.net"));

        let no_https = json!({
            "BackendState": "Running",
            "Self": {"DNSName": "mac.tailnet.ts.net.", "HostName": "mac"},
            "CurrentTailnet": {"MagicDNSEnabled": true},
        });
        let status = parse_status(no_https.to_string().as_bytes()).unwrap();
        assert!(status.logged_in);
        assert_eq!(status.door_name(), None);

        let no_magic_dns = json!({
            "BackendState": "Running",
            "Self": {"DNSName": "mac.tailnet.ts.net.", "HostName": "mac"},
            "CertDomains": ["mac.tailnet.ts.net"],
        });
        let status = parse_status(no_magic_dns.to_string().as_bytes()).unwrap();
        assert_eq!(status.door_name(), None);

        let logged_out = json!({"BackendState": "NeedsLogin", "Self": {"DNSName": ""}});
        let status = parse_status(logged_out.to_string().as_bytes()).unwrap();
        assert!(!status.logged_in);
        assert_eq!(status.door_name(), None);
    }

    #[test]
    fn a_port_is_hides_by_its_record_and_unclaimed_only_in_hides_shape() {
        let ours = json!({"TCP": {"47443": {"HTTPS": true}}, "Web": {"mac.tailnet.ts.net:47443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:4000"}}}}});
        assert_eq!(
            ownership(
                &ours,
                "mac.tailnet.ts.net",
                47443,
                Some(&record(47443, 4000))
            )
            .unwrap(),
            Ownership::Ours { port: 4000 }
        );
        // The same entry without a record, or with a record for another
        // daemon port or HTTPS port, is unclaimed: the door asks its port.
        for record in [None, Some(record(47443, 5000)), Some(record(443, 4000))] {
            assert_eq!(
                ownership(&ours, "mac.tailnet.ts.net", 47443, record.as_ref()).unwrap(),
                Ownership::Unclaimed { port: 4000 }
            );
        }
        // Anything but hide's shape is someone else's: another path, a
        // target off loopback, or a second handler beside it.
        for theirs in [
            json!({"Web": {"mac.tailnet.ts.net:47443": {"Handlers": {"/app": {"Proxy": "http://127.0.0.1:4000"}}}}}),
            json!({"Web": {"mac.tailnet.ts.net:47443": {"Handlers": {"/": {"Proxy": "http://192.168.1.2:4000"}}}}}),
            json!({"Web": {"mac.tailnet.ts.net:47443": {"Handlers": {"/": {"Path": "/srv"}}}}}),
            json!({"Web": {"mac.tailnet.ts.net:47443": {"Handlers": {
                "/": {"Proxy": "http://127.0.0.1:4000"},
                "/grafana": {"Proxy": "http://127.0.0.1:3000"},
            }}}}),
        ] {
            assert!(
                matches!(
                    ownership(&theirs, "mac.tailnet.ts.net", 47443, None).unwrap(),
                    Ownership::Foreign {
                        ours_too: false,
                        ..
                    }
                ),
                "{theirs}"
            );
        }
        assert_eq!(
            ownership(
                &json!({}),
                "mac.tailnet.ts.net",
                47443,
                Some(&record(47443, 4000))
            )
            .unwrap(),
            Ownership::Free
        );
        // A person's own entries on other ports leave the door's port free.
        let elsewhere = json!({"TCP": {"443": {"HTTPS": true}, "22": {"TCPForward": "127.0.0.1:22"}}, "Web": {"mac.tailnet.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3000"}}}}});
        assert_eq!(
            ownership(&elsewhere, "mac.tailnet.ts.net", 47443, None).unwrap(),
            Ownership::Free
        );
        let beside = json!({"Web": {"mac.tailnet.ts.net:47443": {"Handlers": {
            "/": {"Proxy": "http://127.0.0.1:4000"},
            "/grafana": {"Proxy": "http://127.0.0.1:3000"},
        }}}});
        match ownership(
            &beside,
            "mac.tailnet.ts.net",
            47443,
            Some(&record(47443, 4000)),
        )
        .unwrap()
        {
            Ownership::Foreign { target, ours_too } => {
                assert!(ours_too);
                assert!(target.contains("/grafana"), "{target}");
            }
            other => panic!("{other:?}"),
        }
        let tcp = json!({"TCP": {"47443": {"TCPForward": "127.0.0.1:22"}}});
        assert!(matches!(
            ownership(&tcp, "mac.tailnet.ts.net", 47443, None).unwrap(),
            Ownership::Foreign { .. }
        ));
        // The entry an older Hide added on 443 is still read as Hide's there,
        // so the migration removes it and nothing else.
        let old = json!({"TCP": {"443": {"HTTPS": true}}, "Web": {"mac.tailnet.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:4000"}}}}});
        assert_eq!(
            ownership(&old, "mac.tailnet.ts.net", 443, Some(&record(443, 4000))).unwrap(),
            Ownership::Ours { port: 4000 }
        );
    }

    #[test]
    fn a_pinned_cli_is_the_only_one_tried() {
        let dir = tempfile::tempdir().unwrap();
        let missing = CliSource::new(
            Some(dir.path().join("tailscale")),
            true,
            dir.path(),
            Some("/usr/bin:/bin".into()),
        );
        assert_eq!(missing.resolve(), None);
        let script = dir.path().join("tailscale");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        assert_eq!(
            CliSource::new(Some(script.clone()), false, dir.path(), None).resolve(),
            Some(script)
        );
    }

    /// A core on a state folder other than the account's, or under a HOME
    /// other than the account's (a test's, an isolated run's), finds no
    /// Tailscale, even with one on its search path and the system's app
    /// installed, so it never adds a serve entry to the machine's tailnet
    /// name; the account's own core finds it there.
    #[test]
    fn only_the_accounts_own_core_looks_for_the_systems_tailscale() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(if cfg!(windows) {
            "tailscale.exe"
        } else {
            "tailscale"
        });
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let search = Some(dir.path().to_string_lossy().into_owned());
        let own = hide_platform::user_agents::account_home().unwrap();
        assert_eq!(
            CliSource::new(None, false, &own, search.clone()).resolve(),
            None
        );
        // Isolated by HOME alone: the fake home's default folder is "the
        // account's" by name, and still not the account's.
        assert_eq!(
            CliSource::new(None, true, dir.path(), search.clone()).resolve(),
            None
        );
        assert!(CliSource::new(None, true, &own, search).resolve().is_some());
    }
}
