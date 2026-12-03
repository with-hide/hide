//! The system's own OpenSSH server on loopback, for the device link's tests
//! (PRD system-ssh-device-link, test boundary): the device side of a
//! connection is a real `sshd`, so what the system `ssh` and its sign-in do
//! against it is what they do against a device.
//!
//! It runs as this account, which is the only account a server started
//! without root can sign in, with the fixture's host key and authorized key,
//! and every session it starts gets the fixture account's environment
//! (`SetEnv`), so a session's home is the fixture's private one. The client
//! side's config names its own known_hosts and key ([`Sshd::client_config`]),
//! so neither side reads or writes this account's `~/.ssh`.
#![allow(dead_code)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use hide_platform::process::OwnedChild;

const READY_BOUND: Duration = Duration::from_secs(10);
/// How many ports a start tries before it gives up: a port another test's
/// server took between the choice and the bind is answered with a new one.
const PORT_ATTEMPTS: usize = 8;

pub struct Sshd {
    pub port: u16,
    dir: PathBuf,
    child: std::sync::Mutex<Option<OwnedChild>>,
    /// The client key a connection signs in with.
    pub client_key: PathBuf,
    pub known_hosts: PathBuf,
}

/// This account's name, the one the server signs in.
pub fn account() -> String {
    let output = Command::new("id").arg("-un").output().expect("id -un");
    String::from_utf8(output.stdout)
        .expect("account name")
        .trim()
        .to_owned()
}

/// The server program: the system's own, which a CI lane installs where the
/// image has none.
fn program() -> Result<PathBuf> {
    for candidate in ["/usr/sbin/sshd", "/usr/local/sbin/sshd"] {
        if Path::new(candidate).is_file() {
            return Ok(PathBuf::from(candidate));
        }
    }
    bail!("these tests need the system's OpenSSH server (sshd); install openssh-server")
}

impl Sshd {
    /// Starts a server in `dir` whose sessions get `environment`.
    ///
    /// The port is chosen by binding port 0 and letting it go, and the server
    /// binds it a moment later; many tests run a server at once, so another
    /// test's server can take the port in between. The server that lost the
    /// bind says so and exits, and a new port is chosen. Which server
    /// answered is told by this server's own log, never by a connection: a
    /// connection to the port reaches whichever server holds it.
    pub fn start(dir: &Path, environment: &[(OsString, OsString)]) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let dir = hide_platform::fs::identity::canonical(dir)?;
        for name in ["host", "client"] {
            let key = dir.join(name);
            if !key.exists() {
                let status = Command::new("/usr/bin/ssh-keygen")
                    .args(["-q", "-t", "ed25519", "-N", "", "-C", "fixture", "-f"])
                    .arg(&key)
                    .stdin(Stdio::null())
                    .status()?;
                ensure!(status.success(), "ssh-keygen failed for {}", key.display());
            }
        }
        std::fs::copy(dir.join("client.pub"), dir.join("authorized_keys"))?;
        for _ in 0..PORT_ATTEMPTS {
            let sshd = Self::configured(&dir, free_port()?, environment)?;
            match sshd.online(true) {
                Ok(()) => return Ok(sshd),
                Err(error) if sshd.lost_the_bind() => {
                    eprintln!(
                        "sshd lost port {} to another server, choosing another: {error:#}",
                        sshd.port
                    );
                }
                Err(error) => return Err(error),
            }
        }
        bail!("sshd found no free port in {PORT_ATTEMPTS} tries")
    }

    /// The server's files for `port`, written and not started.
    fn configured(dir: &Path, port: u16, environment: &[(OsString, OsString)]) -> Result<Self> {
        let mut set_env = String::from("SetEnv");
        for (name, value) in environment {
            let value = value.to_string_lossy();
            ensure!(
                !value.contains('"') && !value.contains('\n'),
                "a session variable the server cannot carry: {}",
                name.to_string_lossy()
            );
            set_env.push_str(&format!(" \"{}={value}\"", name.to_string_lossy()));
        }
        let config = format!(
            "ListenAddress 127.0.0.1:{port}\n\
             HostKey {host}\n\
             PidFile none\n\
             AuthorizedKeysFile {keys}\n\
             StrictModes no\n\
             UsePAM no\n\
             PasswordAuthentication no\n\
             KbdInteractiveAuthentication no\n\
             PubkeyAuthentication yes\n\
             PermitUserEnvironment no\n\
             LogLevel VERBOSE\n\
             {set_env}\n",
            host = dir.join("host").display(),
            keys = dir.join("authorized_keys").display(),
        );
        std::fs::write(dir.join("sshd_config"), config)?;
        let known_hosts = dir.join("known_hosts");
        let public = std::fs::read_to_string(dir.join("host.pub"))?;
        std::fs::write(
            &known_hosts,
            format!("[127.0.0.1]:{port} {}\n", public.trim()),
        )?;
        Ok(Self {
            port,
            client_key: dir.join("client"),
            known_hosts,
            dir: dir.to_owned(),
            child: std::sync::Mutex::new(None),
        })
    }

    /// Whether this server's log says another server held its port.
    fn lost_the_bind(&self) -> bool {
        self.log().contains(&self.bind_failure())
    }

    /// The line this server's log gets when another server holds its port.
    fn bind_failure(&self) -> String {
        format!(
            "Bind to port {} on 127.0.0.1 failed: Address already in use",
            self.port
        )
    }

    /// Lets the key whose public half is `public` sign in too.
    pub fn authorize(&self, public: &Path) -> Result<()> {
        let key = std::fs::read_to_string(public)?;
        let mut keys = std::fs::OpenOptions::new()
            .append(true)
            .open(self.dir.join("authorized_keys"))?;
        std::io::Write::write_all(&mut keys, key.as_bytes())?;
        Ok(())
    }

    /// The server's host key fingerprint, as ssh shows it.
    pub fn fingerprint(&self) -> Result<String> {
        let output = Command::new("/usr/bin/ssh-keygen")
            .args(["-l", "-E", "sha256", "-f"])
            .arg(self.dir.join("host.pub"))
            .output()?;
        String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .nth(1)
            .map(str::to_owned)
            .context("the host key's fingerprint")
    }

    /// A client config block for `alias` reaching this server: its key, its
    /// known_hosts, and no agent or other file of this account's.
    pub fn client_config(&self, alias: &str) -> String {
        self.client_config_at(alias, self.port)
    }

    /// [`Sshd::client_config`] for a client that reaches this server through
    /// `port` on loopback (a [`super::relay::Relay`]), which the known_hosts
    /// then names as this server too.
    pub fn client_config_through(&self, alias: &str, port: u16) -> Result<String> {
        let public = std::fs::read_to_string(self.dir.join("host.pub"))?;
        let mut known = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.known_hosts)?;
        std::io::Write::write_all(
            &mut known,
            format!("[127.0.0.1]:{port} {}\n", public.trim()).as_bytes(),
        )?;
        Ok(self.client_config_at(alias, port))
    }

    fn client_config_at(&self, alias: &str, port: u16) -> String {
        format!(
            "Host {alias}\n  HostName 127.0.0.1\n  Port {port}\n  User {}\n  IdentityFile {}\n  IdentitiesOnly yes\n  IdentityAgent none\n  UserKnownHostsFile {}\n  GlobalKnownHostsFile /dev/null\n",
            account(),
            self.client_key.display(),
            self.known_hosts.display()
        )
    }

    /// `false` ends the server and every session it holds, as a device that
    /// went away; `true` starts it again on the same port.
    #[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
    pub fn online(&self, value: bool) -> Result<()> {
        let mut child = self.child.lock().expect("sshd child");
        if !value {
            if let Some(mut ended) = child.take() {
                ended.kill_tree().context("ending the SSH server")?;
                let _ = ended.wait();
            }
            return Ok(());
        }
        if child.is_some() {
            return Ok(());
        }
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("sshd.log"))?;
        let mut command = Command::new(program()?);
        // Nothing of this process's environment, such as the operator's
        // Herdr socket, reaches the server or a session it starts.
        #[allow(clippy::disallowed_methods)] // env_clear: a Unix test server's environment
        command.env_clear();
        command
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .args(["-D", "-e", "-f"])
            .arg(self.dir.join("sshd_config"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log);
        // The log is appended to across restarts, so a start reads only what
        // its own server wrote after this point: an earlier start's
        // "Server listening" line is not this server's.
        let from = self.log().len();
        let started = child.insert(OwnedChild::spawn(&mut command)?);
        // Ready is this server's own "Server listening" line for this port.
        // A connection that succeeds proves only that some server holds the
        // port, and a server that lost the bind has exited by then.
        let listening = format!("Server listening on 127.0.0.1 port {}.", self.port);
        let deadline = Instant::now() + READY_BOUND;
        loop {
            let log = self.log();
            let written = log.get(from..).unwrap_or_default();
            if written.contains(&listening) {
                return Ok(());
            }
            if let Some(status) = started.try_wait()? {
                child.take();
                bail!(
                    "sshd exited {status} before it listened on port {}{}: {written}",
                    self.port,
                    if written.contains(&self.bind_failure()) {
                        " (another server holds it)"
                    } else {
                        ""
                    }
                );
            }
            if Instant::now() >= deadline {
                child.take();
                bail!("sshd did not listen: {written}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// How many connections signed in since the server first started.
    pub fn accepted(&self) -> usize {
        self.log().matches("Accepted publickey for").count()
    }

    /// How many connections reached the server since it first started,
    /// signed in or not.
    pub fn connections(&self) -> usize {
        self.log().matches("Connection from ").count()
    }

    /// How many connections the server holds now: each is a process of its
    /// own under the server.
    pub fn open(&self) -> usize {
        let Some(pid) = self
            .child
            .lock()
            .expect("sshd child")
            .as_ref()
            .map(OwnedChild::id)
        else {
            return 0;
        };
        let output = Command::new("pgrep")
            .args(["-P", &pid.to_string()])
            .output();
        output.map_or(0, |output| {
            String::from_utf8_lossy(&output.stdout).lines().count()
        })
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("sshd.log")).unwrap_or_default()
    }

    pub fn stop(&self) -> Result<()> {
        self.online(false)
    }
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn free_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}
