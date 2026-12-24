//! A device's start script (PRD system-ssh-device-link D-02, B22-B24): one
//! POSIX `sh` that runs over the same input and output the device's link
//! then uses, so a device signs in once per connection. The `ssh` or
//! `wsl.exe` that reaches the device runs [`remote_command`] or [`WRAPPER`];
//! the node sends the script as its first line, and then, step by step,
//! waiting for each answer: what the account is ([`probe`]), which of the
//! build's files it already holds ([`install`]), each missing file whole, and
//! the helper's start ([`start`]), after which the same pipes are the
//! helper's link.
//!
//! A Windows device answers the same steps from a PowerShell form of the
//! script (`bootstrap.ps1`). Its OpenSSH runs the remote command in `cmd.exe`
//! by default, which has no `sh`: the one command every login shell is given
//! starts `sh` where there is one and a small PowerShell wrapper where `cmd`
//! runs it, and the wrapper asks for its own script in place of the `sh` one
//! the node sent first ([`probe`]). An MSYS or Cygwin `sh` on Windows (Git
//! Bash as the account's shell) hands over to the same wrapper, so a Windows
//! machine always answers from the PowerShell script.
//!
//! The connection to a core on another machine runs the same script (PRD
//! system-ssh-device-link B33, `super::super::session`), with steps of its
//! own between the probe and the end: a command whose output comes back
//! counted ([`run`]), and the attach role's start in place of the script
//! ([`attach`]). The carrier of the connection two Hides keep over SSH
//! runs a command in the script's place the same way
//! ([`carry`]): `hide device carry --ssh`, whose input and output are then
//! the carrier's.
//!
//! The steps go in lock step on purpose. A file's bytes are read with
//! `head -c <size>`, and macOS's `head` reads through a buffer that would
//! take bytes past the file's end if they were already waiting; the node
//! sends nothing after a file until the device has answered for it, so
//! nothing is ever waiting. The PowerShell script reads through one buffer of
//! its own, which the same rule leaves empty when it hands the link over.
//!
//! A file goes beside its final name in a folder only the account can
//! enter, is checked against its digest and renamed into place, so the final
//! name only ever holds a whole copy, an interrupted install leaves no half
//! file in use, and the next connection sends only what is missing (B23).
//! The install folder and every folder above it must be ones no other
//! account can change (OpenSSH's own rule for key files), checked on the
//! path the folder really is; on Windows by their owners and access lists,
//! by `hide_platform::fs::private`'s rule, with no link anywhere on the path.

use super::*;
use hide_host::serve::{HOME_FOLDER_VARIABLES, agent_home_variables};
use hide_node_link::device::UnsupportedCause;

/// The words that read the script as one line from the link's own input and
/// run it, as a program run without a shell (`wsl.exe -e`) takes them.
pub(crate) const WRAPPER: [&str; 3] = ["sh", "-c", "IFS= read -r s && eval \"$s\""];

/// The remote command an `ssh` runs, in whichever shell the account logs in
/// with. Every POSIX shell (sh, bash, zsh, fish, csh, tcsh) parses all of it
/// and runs only its first statement, which replaces the shell with
/// [`WRAPPER`]; the rest is plain words and single-quoted ones, which none of
/// them reads. `cmd.exe`, Windows OpenSSH's default, knows no single quote:
/// the `&&` inside the first one ends a command, `exec` is no command there,
/// and the `&` inside the last one starts the PowerShell wrapper, with `rem`
/// taking what is left. A PowerShell login shell (5.1 or 7) finds no `exec`,
/// goes on to its next statement, the same wrapper, and casts the last word
/// away.
pub(crate) fn remote_command() -> String {
    let wrapper = powershell_wrapper();
    format!(
        "exec {} {} '{}' ; {POWERSHELL} '{wrapper}' ; [void]'& {POWERSHELL} \"{wrapper}\" & rem '",
        WRAPPER[0], WRAPPER[1], WRAPPER[2]
    )
}

/// Windows PowerShell 5.1, which every Windows 10 and 11 has, with no
/// profile of the account's and nothing it could stop to ask. Its .NET is
/// the one whose access lists the script reads, so a PowerShell 7 login
/// shell starts it too rather than running the wrapper itself.
const POWERSHELL: &str = "powershell.exe -NoProfile -NonInteractive -Command";

/// The PowerShell that runs on a Windows device in place of `sh`: it says it
/// wants its own script (`script powershell`), drops every line before a
/// byte count (the `sh` script the node sent before it knew), and runs the
/// script of that many bytes that follows ([`powershell_script`]), with
/// `$stdin` and `$stdout` the link's unbuffered input and output. It reads a
/// byte at a time, so it takes nothing past the script.
///
/// They are synchronous file streams on the handles of .NET's console
/// streams (their non-public instance field `_handle`, binding flags `36`),
/// not the console streams themselves: on Windows OpenSSH's overlapped pipes
/// a console stream's read that has to wait never returns, so the wrapper
/// waiting for its script after its ask, or for bytes the network brought
/// late, hung and left its `powershell.exe` on the device
/// (with-hide/hide#2761). A file stream reads with the plain `ReadFile`
/// every program the session runs reads with, which waits on an overlapped
/// pipe and an ordinary one (a local start, a test) alike; an overlapped
/// stream would not, since on an ordinary pipe it waits for completions that
/// never come.
///
/// It turns PowerShell's module auto-loading off and imports the one module
/// the wrapper and the script use (`Write-Output`, `New-Object`, `Add-Type`)
/// by name. Auto-loading finds a cmdlet by reading every module on the
/// module path, which an account's module analysis cache answers when it is
/// warm; with that cache unusable, a fresh CI runner's 260 modules took a
/// first `Write-Output` 12 to 38 s, saying nothing meanwhile, and the
/// per-user cache never warmed between starts (with-hide/hide-private#580).
/// The import by name costs under a second cold, and a cmdlet outside it
/// fails at once by name instead of starting that scan.
///
/// It travels as plain words inside every shell's quotes at once, so it holds
/// no character any of them would read there (checked by a test): no quote,
/// none of `cmd.exe`'s `& | < > ^ %`, no `!` (csh's history), no `\` (fish's
/// escape) and no backtick. It is readable PowerShell rather than an encoded
/// one, which Windows' malware scan refuses beside the `sh` words.
const POWERSHELL_WRAPPER: &str = "
$PSModuleAutoLoadingPreference=[Management.Automation.PSModuleAutoLoadingPreference]::None;
Import-Module Microsoft.PowerShell.Utility;
$ci=[Console]::OpenStandardInput();$co=[Console]::OpenStandardOutput();
$f=$ci.GetType().GetField((Write-Output _handle),[Reflection.BindingFlags]36);
$stdin=New-Object IO.FileStream($f.GetValue($ci),[IO.FileAccess]::Read,1,$false);
$stdout=New-Object IO.FileStream($f.GetValue($co),[IO.FileAccess]::Write,1,$false);
$b=[Text.Encoding]::ASCII.GetBytes(((Write-Output HIDE1 script powershell) -join [char]9)+[char]10);
$stdout.Write($b,0,$b.Length);$stdout.Flush();
$n=0;
while(1){
$m=New-Object IO.MemoryStream;
while(1){$c=$stdin.ReadByte();if($c -lt 0){exit 0};if($c -eq 10){break};$m.WriteByte($c)};
if([int]::TryParse([Text.Encoding]::ASCII.GetString($m.ToArray()),[ref]$n)){break}
};
if($n -le 0 -or $n -gt 4194304){exit 65};
$s=New-Object byte[] $n;$r=0;
while($r -lt $n){$k=$stdin.Read($s,$r,$n-$r);if($k -le 0){exit 0};$r+=$k};
iex ([Text.Encoding]::UTF8.GetString($s))
";

/// [`POWERSHELL_WRAPPER`] as the one line every shell is given.
fn powershell_wrapper() -> String {
    POWERSHELL_WRAPPER
        .lines()
        .map(str::trim)
        .collect::<String>()
}

/// The Windows device's script (`bootstrap.ps1`), which the wrapper runs.
const POWERSHELL_SCRIPT: &str = include_str!("bootstrap.ps1");

/// What the wrapper answers when it runs, asking for [`powershell_script`].
const ASKS_FOR_POWERSHELL: [&str; 2] = ["script", "powershell"];

/// The variables the ssh session sets for what it runs, which both scripts
/// clear before their first step, so nothing a step starts carries them:
/// the helper, the attach role, and a command ([`run`]), such as the
/// `hide connect` that starts a paired machine's own core, which runs on
/// with what it started with. A program in a pane is on the device, not in
/// an ssh session, and one that reads them as an ssh login (Antigravity
/// keeps its sign-in in a file then, not in the device's keychain) misses
/// what the device's own account holds (with-hide/hide#2776).
const SSH_SESSION_VARIABLES: [&str; 3] = ["SSH_CLIENT", "SSH_CONNECTION", "SSH_TTY"];

/// The PowerShell script's text, with the variables a home of the node's
/// own clears, the agent homes it sets and the ssh session's variables it
/// clears before its first step.
fn powershell_text() -> String {
    let variables = HOME_FOLDER_VARIABLES
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(",");
    let agents = agent_home_variables()
        .iter()
        .map(|(variable, folder)| format!("'{variable}={folder}'"))
        .collect::<Vec<_>>()
        .join(",");
    let session = SSH_SESSION_VARIABLES
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(",");
    POWERSHELL_SCRIPT
        .replace("@HOME_FOLDER_VARIABLES@", &variables)
        .replace("@AGENT_HOMES@", &agents)
        .replace("@SSH_SESSION_VARIABLES@", &session)
        .replace("@CARRY_ABSENT@", CARRY_ABSENT)
}

/// The PowerShell script as the wrapper reads it: its size in bytes on a
/// line, then its UTF-8 text.
fn powershell_script() -> String {
    let text = powershell_text();
    format!("{}\n{text}", text.len())
}

/// The `carry` step's refusal when the program it names is not there, in
/// both scripts' words: read by `SessionError::carried_program_absent`,
/// never by its text elsewhere.
pub(crate) const CARRY_ABSENT: &str = "the program to carry is not there";

/// The script, one statement per line; [`script_line`] joins it into the
/// single line [`WRAPPER`] reads. Every line ends where a space may follow.
const SCRIPT: &str = r#"
set -fu;
case $(uname -s) in MINGW*|MSYS*|CYGWIN*) MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' exec @POWERSHELL@ '@WRAPPER@';; esac;
T=$(printf '\t');
say() { printf 'HIDE1'; for w in "$@"; do printf '\t%s' "$w"; done; printf '\n'; };
uid=$(id -u) || exit 65;
me=$(id -un) || exit 65;
mid=${HIDE_MACHINE_ID:-};
if [ -z "$mid" ] && [ -r /etc/machine-id ]; then mid=$(cat /etc/machine-id); fi;
if [ -z "$mid" ] && [ -x /usr/sbin/ioreg ]; then mid=$(/usr/sbin/ioreg -rd1 -c IOPlatformExpertDevice | sed -n 's/.*"IOPlatformUUID" = "\(.*\)".*/\1/p'); fi;
hs=yes;
if command -v sha256sum >/dev/null 2>&1; then sum() { sha256sum < "$1" | cut -d ' ' -f 1; };
elif command -v shasum >/dev/null 2>&1; then sum() { shasum -a 256 < "$1" | cut -d ' ' -f 1; };
else hs=none; sum() { echo none; }; fi;
gz=-; if command -v gzip >/dev/null 2>&1; then gz=gzip; fi;
unpack() { case $1 in zput) gzip -dc 2>/dev/null || { cat >/dev/null; return 1; };; *) cat;; esac; };
safe() { set -- $(ls -ldn -- "$1" 2>/dev/null); case ${1:-} in d*) ;; *) return 3;; esac; [ "${3:-}" = "$uid" ] || [ "${3:-}" = 0 ] || return 1; case $1 in ?????w*|????????w*) ;; *) return 0;; esac; [ "$3" = 0 ] || return 2; case $1 in ?????????[tT]*) return 0;; esac; return 2; };
mine() { set -- $(ls -ldn -- "$1" 2>/dev/null); [ "${3:-}" = "$uid" ] || return 1; case ${1:-} in ?????w*|????????w*) return 1;; esac; return 0; };
store() { { (umask 077; mkdir -p -- "${1%/*}") && cat > "$1"; } || { cat > /dev/null; return 1; }; };
below() { u=$root; ur=$1; while :; do up=${ur%%/*}; case $up in ''|.|..) ub="$1 is not a path below the install folder"; return 1;; esac; u=$u/$up; [ ! -L "$u" ] || { ub="$u is a link, so the helper was not installed there; remove it on the device"; return 1; }; case $ur in */*) ur=${ur#*/};; *) return 0;; esac; if [ ! -d "$u" ]; then [ -n "${2:-}" ] || return 0; (umask 077; mkdir -- "$u") 2>/dev/null || { [ -d "$u" ] && [ ! -L "$u" ]; } || { ub="$u could not be made"; return 1; }; fi; mine "$u" || { ub="$u belongs to another account or can be changed by one, so the helper was not installed there; remove it on the device"; return 1; }; done; };
o= e= x= t=;
trap 'rm -f -- ${o:+"$o"} ${e:+"$e"} ${x:+"$x"} ${t:+"$t"}' EXIT;
trap 'exit 129' HUP; trap 'exit 130' INT; trap 'exit 141' PIPE; trap 'exit 143' TERM;
unset @SSH_SESSION_VARIABLES@;
say probe "$me" "${HOME:-}" "$(uname -s)" "$(uname -m)" "${mid:--}" "$hs" "$gz";
root=;
while IFS=$T read -r cmd a b c d; do
case $cmd in
root) case $a in /*) ;; *) say fail "the install folder $a is not absolute"; continue;; esac;
(umask 077; mkdir -p -- "$a") 2>/dev/null || { say fail "$a could not be made"; continue; };
r=$(cd -P -- "$a" 2>/dev/null && pwd -P) || { say fail "$a could not be opened"; continue; };
bad=; rest=${r#/}; p=;
while [ -n "$rest" ]; do part=${rest%%/*}; case $rest in */*) rest=${rest#*/};; *) rest=;; esac; [ -n "$rest" ] || break; p=$p/$part; safe "$p"; case $? in 0) ;; 1) bad="$p belongs to another account, so the helper was not installed under it; choose another install root"; break;; *) bad="$p can be changed by its group or by other accounts, so the helper was not installed under it; remove that write access on the device (chmod go-w $p) or choose another install root"; break;; esac; done;
[ -z "$bad" ] || { say fail "$bad"; continue; };
chmod 700 -- "$r" 2>/dev/null;
mine "$r" && [ ! -L "$a" ] || { say fail "$r must be a folder owned by the account and not writable by others; the helper was not installed"; continue; };
root=$r; say root "$r";;
held) [ -n "$root" ] || { say fail "no install folder was chosen"; exit 65; }; i=0;
while [ "$i" -lt "$a" ] && IFS=$T read -r rel dig; do i=$((i+1)); f=$root/$rel; if below "$rel" && [ -f "$f" ] && [ ! -L "$f" ] && mine "$f" && [ "$(sum "$f")" = "$dig" ]; then say held "$rel"; fi; done;
say end;;
put|zput) [ -n "$root" ] || { say fail "no install folder was chosen"; exit 65; }; below "$a" make || { head -c "$d" >/dev/null; say fail "$ub"; continue; }; f=$root/$a; t=${f%/*}/.upload-${f##*/}-$$;
find "${f%/*}" -maxdepth 1 -name '.upload-*' -mmin +10 -exec rm -f {} + 2>/dev/null;
if head -c "$d" | unpack "$cmd" | store "$t" && [ "$(sum "$t")" = "$b" ] && chmod -- "$c" "$t" && mv -f -- "$t" "$f"; then t=; say ok; else rm -f -- "$t"; t=; say fail "$a did not arrive whole"; fi;;
start) [ -n "$root" ] || { say fail "no install folder was chosen"; exit 65; }; h=$root/$a;
below "$a" || { say fail "$ub"; exit 65; }; [ -x "$h" ] && mine "$h" || { say fail "the helper $h is missing or can be changed by other accounts"; exit 65; };
case ${b:--} in -) ;; *) { (umask 077; mkdir -p -- "$b") && HOME=$b && export HOME && unset @HOME_FOLDER_VARIABLES@@AGENT_HOMES@; } || { say fail "the home $b could not be made"; exit 65; };; esac;
cd -- "$HOME" 2>/dev/null || :;
say start; exec "$h" node serve;;
run) set --; i=0; while [ "$i" -lt "$a" ] && IFS= read -r w; do set -- "$@" "$w"; i=$((i+1)); done;
o=$(mktemp "${TMPDIR:-/tmp}/hide-run.XXXXXX") && e=$(mktemp "${TMPDIR:-/tmp}/hide-run.XXXXXX") && x=$(mktemp "${TMPDIR:-/tmp}/hide-run.XXXXXX") || { rm -f -- ${o:+"$o"} ${e:+"$e"}; o= e= x=; say fail "no temporary file for the command's output"; continue; };
{ { command "$@" </dev/null; echo $? >"$x"; } 2>&1 1>&3 3>&- | head -c $((b+1)) >"$e"; } 3>&1 | head -c $((b+1)) >"$o";
s=$(cat -- "$x"); s=${s:-255}; ol=$(($(wc -c <"$o"))); el=$(($(wc -c <"$e")));
if [ "$ol" -gt "$b" ] || [ "$el" -gt "$b" ]; then say big "$s" "$ol" "$el"; else say ran "$s" "$ol" "$el"; cat -- "$o" "$e"; fi;
rm -f -- "$o" "$e" "$x"; o= e= x=;;
attach) [ -x "$a" ] || { say fail "$a is missing"; exit 65; };
cd -- "${HOME:-/}" 2>/dev/null || :;
say attach; case $b in -) exec "$a" attach;; *) exec "$a" attach --state-dir "$b";; esac;;
carry) set --; i=0; while [ "$i" -lt "$a" ] && IFS= read -r w; do set -- "$@" "$w"; i=$((i+1)); done;
[ "$#" -gt 0 ] && [ -x "$1" ] || { say fail "@CARRY_ABSENT@"; exit 65; };
cd -- "${HOME:-/}" 2>/dev/null || :;
say carry; exec "$@";;
*) say fail "unknown step $cmd"; exit 64;;
esac;
done
"#;

/// Each agent's home variable set to its folder inside the home `$b` names,
/// made private, as the POSIX script's commands.
fn posix_agent_homes() -> String {
    agent_home_variables()
        .iter()
        .map(|(variable, folder)| {
            format!(
                " && (umask 077; mkdir -p -- \"$b/{folder}\") && {variable}=$b/{folder} && export {variable}"
            )
        })
        .collect()
}

/// The script as the one line [`WRAPPER`] reads, with its line end. On
/// Windows, under an MSYS or Cygwin `sh`, its first statement hands the link
/// to the PowerShell wrapper, which asks for its own script as it does under
/// `cmd.exe`.
pub(crate) fn script_line() -> String {
    let mut line = SCRIPT
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .replace("@POWERSHELL@", POWERSHELL)
        .replace("@WRAPPER@", &powershell_wrapper())
        .replace("@HOME_FOLDER_VARIABLES@", &HOME_FOLDER_VARIABLES.join(" "))
        .replace("@AGENT_HOMES@", &posix_agent_homes())
        .replace("@SSH_SESSION_VARIABLES@", &SSH_SESSION_VARIABLES.join(" "))
        .replace("@CARRY_ABSENT@", CARRY_ABSENT);
    line.push('\n');
    line
}

/// How a start script's lines arrive and its steps are sent: the child's
/// pipes, read by the transport, which also reads the child's error output
/// as it signs in.
pub(crate) trait Pipe {
    fn send(&mut self, bytes: &[u8], until: Instant) -> Result<(), String>;
    /// The next line of the device's output, without its end.
    fn line(&mut self, until: Instant) -> Result<Vec<u8>, Stop>;
    /// At most `max` bytes of the device's output, at least one, for a step
    /// that answers in counted bytes.
    fn bytes(&mut self, max: usize, until: Instant) -> Result<Vec<u8>, Stop>;
}

/// Why no line came.
#[derive(Debug)]
pub(crate) enum Stop {
    /// Nothing within the time given.
    Quiet,
    /// The device's output ended.
    Ended(String),
}

/// The most lines a login file may print before the script answers; they
/// are skipped (a greeting a login file prints).
const MAX_GREETING_LINES: usize = 256;
/// How long the install may go with nothing moving: one answer, or one
/// [`INSTALL_CHUNK`] of a file. No bound covers the files together, since a
/// file cut off starts over on the next connection: a link too slow for one
/// file within such a bound would send that file again forever.
const INSTALL_STALL: Duration = Duration::from_secs(180);
/// How much of a file is sent under one [`INSTALL_STALL`].
const INSTALL_CHUNK: usize = 256 * 1024;
/// How long a step that is not a file has to answer.
const STEP_TIMEOUT: Duration = Duration::from_secs(30);

/// What the account answered.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Facts {
    pub user: String,
    pub home: String,
    pub os: String,
    pub arch: String,
    /// The machine's own id, lowercased, as `hide_platform::host::machine_id`
    /// reads it there. A consent binds to it (D-09), so a machine that
    /// reports none is refused before anything is installed.
    pub machine_id: String,
    /// Whether the account unpacks a gzip stream (`gzip` on a POSIX device,
    /// .NET on Windows), so an install sends its files packed
    /// (with-hide/hide-private#582); a device without it takes them as they
    /// are.
    pub unpacks: bool,
}

#[derive(Debug)]
pub(crate) enum ProbeError {
    /// The device never answered.
    Stopped(Stop),
    /// It answered, and it is not a machine this build runs on.
    Unsupported {
        cause: UnsupportedCause,
        reason: String,
    },
}

/// Sends the script and reads the account's answer, skipping what a login
/// file printed before it. A Windows device's wrapper asks for the
/// PowerShell script first, which it is sent once.
pub(crate) fn probe(pipe: &mut dyn Pipe, until: Instant) -> Result<Facts, ProbeError> {
    let send = |pipe: &mut dyn Pipe, line: String| {
        pipe.send(line.as_bytes(), until)
            .map_err(|reason| ProbeError::Stopped(Stop::Ended(reason)))
    };
    send(pipe, script_line())?;
    let mut asked = false;
    for _ in 0..MAX_GREETING_LINES {
        let line = pipe.line(until).map_err(ProbeError::Stopped)?;
        let Some(fields) = answer(&line) else {
            continue;
        };
        if !asked && fields == ASKS_FOR_POWERSHELL {
            asked = true;
            send(pipe, powershell_script())?;
            continue;
        }
        return read_probe(&fields)
            .map_err(|(cause, reason)| ProbeError::Unsupported { cause, reason });
    }
    Err(ProbeError::Unsupported {
        cause: UnsupportedCause::Probe,
        reason: format!(
            "The device printed more than {MAX_GREETING_LINES} lines before Hide's start script answered"
        ),
    })
}

/// A line of the script's (`HIDE1` and tab-separated fields), or `None` for
/// anything else.
fn answer(line: &[u8]) -> Option<Vec<String>> {
    let line = std::str::from_utf8(line).ok()?;
    let mut fields = line.split('\t');
    (fields.next()? == "HIDE1").then(|| fields.map(str::to_owned).collect())
}

/// The account's answer, or why the device is not one this build serves,
/// with the class analytics counts.
fn read_probe(fields: &[String]) -> Result<Facts, (UnsupportedCause, String)> {
    let [step, user, home, system, machine, id, digest, unpack] = fields else {
        return Err((
            UnsupportedCause::Probe,
            format!("The device answered an unreadable probe: {fields:?}"),
        ));
    };
    if step != "probe" {
        return Err((
            UnsupportedCause::Probe,
            format!("The device's start script failed: {}", fields.join(" ")),
        ));
    }
    let (os, arch) = platform_of(&format!("{system} {machine}"))
        .map_err(|reason| (UnsupportedCause::Platform, reason))?;
    let windows = os == "windows";
    let named = if windows {
        windows_user_name(user)
    } else {
        hide_platform::wsl::valid_user_name(user)
    };
    if !named {
        return Err((
            UnsupportedCause::UserName,
            format!("The device's account {user:?} is not a name Hide can run as"),
        ));
    }
    // A home in the wire spelling of the device's own system: `/home/me`, or
    // `C:/Users/me` on Windows.
    let rooted = if windows {
        !home.starts_with('/') && hide_platform::path::is_wire_absolute(home)
    } else {
        home.starts_with('/')
    };
    if !rooted || home.chars().any(char::is_control) {
        return Err((
            UnsupportedCause::Home,
            "The device's account has no usable home folder".to_owned(),
        ));
    }
    if digest != "yes" {
        return Err((
            UnsupportedCause::Checksum,
            "The device has neither sha256sum nor shasum, which Hide checks its install with"
                .to_owned(),
        ));
    }
    let machine_id = id.trim().to_lowercase();
    if !valid_machine_id(&machine_id) {
        return Err((UnsupportedCause::MachineId, NO_MACHINE_ID.to_owned()));
    }
    Ok(Facts {
        user: user.clone(),
        home: home.clone(),
        os,
        arch,
        machine_id,
        unpacks: unpack == "gzip",
    })
}

/// Why a machine that names itself by no usable id gets nothing installed:
/// the consent binds to that id, and without it this machine cannot be told
/// from another that answers at the same address.
pub(crate) const NO_MACHINE_ID: &str = "The device reports no machine id (/etc/machine-id, or a Mac's hardware id), so Hide cannot tell it from another machine at this address and installs nothing; give it one (on Linux, `sudo systemd-machine-id-setup`) and connect again";

/// A Windows account name as the system allows it: at most 256 characters
/// (`UNLEN`), none of them a control character or one Windows reserves in
/// account names. Any script may be in it, so a name such as `이호연` is one.
fn windows_user_name(user: &str) -> bool {
    !user.is_empty()
        && user.chars().count() <= 256
        && !user
            .chars()
            .any(|c| c.is_control() || "\"/\\[]:;|=,+*?<>".contains(c))
}

/// An id as a system writes it: letters, digits and `-`, `_` or `.`, at most
/// 128 of them; `-` alone is the script's word for none.
fn valid_machine_id(id: &str) -> bool {
    id != "-"
        && (1..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// What the install did: where the helper is and how the files arrived.
pub(crate) struct Installed {
    pub helper_path: String,
    /// The helper's own path under the install folder, for [`start`].
    pub helper_relative: String,
    pub fresh: bool,
    pub upload: Upload,
}

/// Puts `payload` in its version folder under `helper_root` (`~/` is the
/// account's home), sending only the files the device does not already hold
/// whole, each packed with gzip when the device `unpacks` it
/// ([`Facts::unpacks`]): the link, not the device's disk, is what an install
/// waits on (with-hide/hide-private#582). The digest a file is checked
/// against is its own, so a stream that did not unpack whole fails as a file
/// that did not arrive.
pub(crate) fn install(
    pipe: &mut dyn Pipe,
    helper_root: &str,
    home: &str,
    payload: &Payload,
    unpacks: bool,
) -> Result<Installed, EstablishError> {
    use hide_node_link::device::InstallStop::{Local, Refused};
    let stalled = || Instant::now() + INSTALL_STALL;
    let failed = |stop, reason: String| EstablishError::install(stop, reason);
    let root = match helper_root.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", home.trim_end_matches('/')),
        None if hide_platform::path::is_wire_absolute(helper_root) => helper_root.to_owned(),
        None => {
            return Err(failed(
                Local,
                format!(
                    "The helper install root {helper_root:?} must be absolute or start with ~/"
                ),
            ));
        }
    };
    if root.split('/').any(|part| part == ".." || part == ".") || !plain(&root) {
        return Err(failed(
            Local,
            "The helper install root is not a plain path".to_owned(),
        ));
    }
    let resolved = match step(pipe, &format!("root\t{root}\n"), stalled())?.as_slice() {
        [kind, resolved] if kind == "root" && hide_platform::path::is_wire_absolute(resolved) => {
            resolved.clone()
        }
        other => return Err(failed(Refused, refusal(other))),
    };
    let version = &payload.version()[..16];
    let files: Vec<(String, &Package)> = payload
        .files
        .iter()
        .map(|file| (format!("{version}/{}", file.relative), file))
        .collect();
    if files.iter().any(|(relative, _)| !plain(relative)) {
        return Err(failed(
            Local,
            "The build names a file Hide cannot send".to_owned(),
        ));
    }
    let mut asked = format!("held\t{}\n", files.len());
    for (relative, file) in &files {
        asked.push_str(&format!("{relative}\t{}\n", file.digest));
    }
    send(pipe, asked.as_bytes(), stalled())?;
    let mut held = std::collections::BTreeSet::new();
    loop {
        match read_step(pipe, stalled())?.as_slice() {
            [kind, relative] if kind == "held" => {
                held.insert(relative.clone());
            }
            [kind] if kind == "end" => break,
            other => return Err(failed(Refused, refusal(other))),
        }
    }
    let mut upload = Upload {
        missing: payload.missing.clone(),
        ..Upload::default()
    };
    let mut fresh = false;
    for (index, (relative, file)) in files.iter().enumerate() {
        if held.contains(relative) {
            upload.reused += 1;
            continue;
        }
        let mode = if file.executable { "700" } else { "600" };
        let packed = if unpacks {
            let started = Instant::now();
            let packed = pack(&file.bytes).map_err(|error| {
                failed(Local, format!("{relative} could not be packed: {error}"))
            })?;
            upload.pack_ms += started.elapsed().as_millis() as u64;
            Some(packed)
        } else {
            None
        };
        let (step, wire) = match &packed {
            Some(packed) => ("zput", packed.as_slice()),
            None => ("put", file.bytes.as_slice()),
        };
        send(
            pipe,
            format!(
                "{step}\t{relative}\t{}\t{mode}\t{}\n",
                file.digest,
                wire.len()
            )
            .as_bytes(),
            stalled(),
        )?;
        for chunk in wire.chunks(INSTALL_CHUNK) {
            send(pipe, chunk, stalled())?;
        }
        upload.bytes += file.bytes.len() as u64;
        upload.wire += wire.len() as u64;
        match read_step(pipe, stalled())?.as_slice() {
            [kind] if kind == "ok" => {
                upload.sent += 1;
                fresh |= index == 0;
            }
            [kind, reason] if kind == "fail" => {
                // The helper must arrive before it starts; an optional kit
                // part the kit reports.
                if index == 0 {
                    return Err(failed(
                        Refused,
                        format!("The device could not take {reason}"),
                    ));
                }
                upload.missing.push(reason.clone());
            }
            other => return Err(failed(Refused, refusal(other))),
        }
    }
    let helper = payload
        .files
        .first()
        .ok_or_else(|| failed(Local, "The build carries no helper".to_owned()))?;
    let helper_relative = format!("{version}/{}", helper.relative);
    Ok(Installed {
        helper_path: format!("{resolved}/{helper_relative}"),
        helper_relative,
        fresh,
        upload,
    })
}

/// `bytes` as one gzip member, at the fast level: a program packs to about
/// a third, and a slower level saves little more on the link for much more
/// of the node's time.
fn pack(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::io::Write;
    let mut packer = flate2::write::GzEncoder::new(
        Vec::with_capacity(bytes.len() / 2),
        flate2::Compression::fast(),
    );
    packer.write_all(bytes)?;
    packer.finish()
}

/// Starts the helper in place of the script; from its answer on, the pipes
/// are the helper's link. `home`, an absolute path in the device's own wire
/// spelling, is the home the helper runs with in place of the account's
/// (`HIDE_DEV_DEVICE_HOME`, [`super::super::device::resolve_device_home`]),
/// made private where it is missing. Every per-user folder the helper and
/// what it starts read follows it: `HOME`, on Windows also `USERPROFILE`,
/// `APPDATA`, `LOCALAPPDATA`, `TEMP` and `TMP` made under it, every
/// variable that would move one elsewhere ([`HOME_FOLDER_VARIABLES`])
/// cleared, and each agent's own home variable set to its folder under it
/// ([`agent_home_variables`]), in both scripts. A start the device's
/// system refused is [`EstablishError::NotStarted`] with that system's own
/// error code, which only the Windows script says (`blocked`).
pub(crate) fn start(
    pipe: &mut dyn Pipe,
    helper_relative: &str,
    home: Option<&str>,
) -> Result<(), EstablishError> {
    if !plain(helper_relative) {
        return Err(EstablishError::Helper(
            "The device's helper path is not a plain name".to_owned(),
        ));
    }
    let home = match home {
        None => "-",
        Some(home) if remote_path(home) => home,
        Some(_) => {
            return Err(EstablishError::Helper(
                "The device's home is not a plain absolute path".to_owned(),
            ));
        }
    };
    let deadline = Instant::now() + STEP_TIMEOUT;
    match step(
        pipe,
        &format!("start\t{helper_relative}\t{home}\n"),
        deadline,
    )?
    .as_slice()
    {
        [kind] if kind == "start" => Ok(()),
        [kind, code] if kind == "blocked" => {
            let code = code.parse::<i64>().map_err(|_| {
                EstablishError::Helper(format!(
                    "The device answered the helper's start with {code:?}"
                ))
            })?;
            Err(EstablishError::NotStarted {
                code: Some(code),
                reason: format!("The device's system did not start Hide's helper (error {code})"),
            })
        }
        other => Err(EstablishError::Helper(refusal(other))),
    }
}

/// Puts this build, whole, in its version folder under `root` on a machine
/// that already runs a build of Hide's (a core update, PRD
/// core-host-node-move B10), sending only the files it lacks or holds
/// damaged, packed as [`install`] packs them. Answers where the build's
/// `hided` is.
pub(crate) fn install_build(
    pipe: &mut dyn Pipe,
    root: &str,
    home: &str,
    payload: Payload,
    unpacks: bool,
) -> Result<String, EstablishError> {
    if !payload.missing.is_empty() {
        return Err(EstablishError::install(
            hide_node_link::device::InstallStop::Local,
            format!(
                "This build cannot update a core without all of its parts: {}",
                payload.missing.join("; ")
            ),
        ));
    }
    install(pipe, root, home, &payload, unpacks).map(|installed| installed.helper_path)
}

/// Why a step of a connection to a core's machine did not finish. After
/// any but [`StepError::Refused`] the script's input and output are out of
/// step, and the connection is not used again.
#[derive(Debug)]
pub enum StepError {
    /// The connection ended, or answered nothing in time: what the step did
    /// there is unknown.
    Lost(String),
    /// The machine answered that the step failed, and why.
    Refused(String),
}

impl fmt::Display for StepError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lost(reason) => write!(formatter, "the connection was lost: {reason}"),
            Self::Refused(reason) => formatter.write_str(reason),
        }
    }
}

/// What a command run on the machine answered.
#[derive(Debug)]
pub struct Ran {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// The most of a counted answer taken from the pipe at once.
const COUNTED_CHUNK: usize = 64 * 1024;

fn lost(stop: Stop) -> StepError {
    StepError::Lost(match stop {
        Stop::Quiet => "the machine did not answer in time".to_owned(),
        Stop::Ended(reason) => reason,
    })
}

/// Sends `line` and reads the script's answer to it.
fn ask(pipe: &mut dyn Pipe, line: &str, until: Instant) -> Result<Vec<String>, StepError> {
    pipe.send(line.as_bytes(), until).map_err(StepError::Lost)?;
    let answered = pipe.line(until).map_err(lost)?;
    answer(&answered).ok_or_else(|| {
        StepError::Lost(format!(
            "the machine answered {:?}",
            String::from_utf8_lossy(&answered)
        ))
    })
}

/// Exactly `size` bytes of the pipe, handed to `take` as they arrive, each
/// chunk within `stall` of the one before.
fn counted(
    pipe: &mut dyn Pipe,
    size: u64,
    stall: Duration,
    take: &mut dyn FnMut(&[u8]) -> Result<(), StepError>,
) -> Result<(), StepError> {
    let mut left = size;
    while left > 0 {
        let wanted = usize::try_from(left)
            .unwrap_or(usize::MAX)
            .min(COUNTED_CHUNK);
        let chunk = pipe.bytes(wanted, Instant::now() + stall).map_err(lost)?;
        take(&chunk)?;
        left -= chunk.len() as u64;
    }
    Ok(())
}

fn number<T: std::str::FromStr>(field: &str) -> Result<T, StepError> {
    field.parse().map_err(|_| {
        StepError::Lost(format!(
            "the machine answered an unreadable count {field:?}"
        ))
    })
}

/// Runs `argv` on the machine with no input, from the account's home, and
/// answers its exit status and output, each at most `cap` bytes: the script
/// keeps no more than one byte past the cap of either while the command
/// writes, and a command that writes past it is refused (the command ends
/// on its next write). A command still running at `until` loses the
/// connection, and the command is not waited for; the script removes its
/// temporary files however it ends.
pub(crate) fn run(
    pipe: &mut dyn Pipe,
    argv: &[String],
    cap: usize,
    until: Instant,
) -> Result<Ran, StepError> {
    if argv.is_empty() || !argv.iter().all(|word| plain(word)) {
        return Err(StepError::Refused(
            "The command names a word Hide cannot send".to_owned(),
        ));
    }
    let mut asked = format!("run\t{}\t{cap}\n", argv.len());
    for word in argv {
        asked.push_str(word);
        asked.push('\n');
    }
    match ask(pipe, &asked, until)?.as_slice() {
        [kind, status, out, err] if kind == "ran" => {
            let (status, out, err): (i32, u64, u64) = (number(status)?, number(out)?, number(err)?);
            if out > cap as u64 || err > cap as u64 {
                return Err(StepError::Lost(
                    "the machine sent more output than it was asked for".to_owned(),
                ));
            }
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let left = until.saturating_duration_since(Instant::now());
            counted(pipe, out, left, &mut |chunk| {
                stdout.extend_from_slice(chunk);
                Ok(())
            })?;
            counted(pipe, err, left, &mut |chunk| {
                stderr.extend_from_slice(chunk);
                Ok(())
            })?;
            Ok(Ran {
                status,
                stdout,
                stderr,
            })
        }
        [kind, ..] if kind == "big" => Err(StepError::Refused(format!(
            "the command wrote more than {cap} bytes"
        ))),
        other => Err(StepError::Refused(refusal(other))),
    }
}

/// Starts `program attach` in place of the script, with `--state-dir` when
/// one is named; from its answer on, the pipes are the attach role's.
pub(crate) fn attach(
    pipe: &mut dyn Pipe,
    program: &str,
    state_dir: Option<&str>,
) -> Result<(), StepError> {
    let state_dir = state_dir.unwrap_or("-");
    if !remote_path(program) || (state_dir != "-" && !remote_path(state_dir)) {
        return Err(StepError::Refused(
            "The core's program or state folder is not a plain absolute path".to_owned(),
        ));
    }
    match ask(
        pipe,
        &format!("attach\t{program}\t{state_dir}\n"),
        Instant::now() + STEP_TIMEOUT,
    )?
    .as_slice()
    {
        [kind] if kind == "attach" => Ok(()),
        other => Err(StepError::Refused(refusal(other))),
    }
}

/// Starts `argv` in place of the script, its first word an absolute path in
/// the machine's wire spelling; from its answer on, the pipes are that
/// program's. What carries the connection two Hides keep over SSH:
/// `hide device carry --ssh`. A program that is not there is
/// refused by the script, and the session ends.
pub(crate) fn carry(pipe: &mut dyn Pipe, argv: &[String]) -> Result<(), StepError> {
    let fits = argv.first().is_some_and(|program| remote_path(program))
        && argv.iter().all(|word| plain(word));
    if !fits {
        return Err(StepError::Refused(
            "The carrier's program is not a plain absolute path".to_owned(),
        ));
    }
    let mut asked = format!("carry\t{}\n", argv.len());
    for word in argv {
        asked.push_str(word);
        asked.push('\n');
    }
    match ask(pipe, &asked, Instant::now() + STEP_TIMEOUT)?.as_slice() {
        [kind] if kind == "carry" => Ok(()),
        other => Err(StepError::Refused(refusal(other))),
    }
}

/// An absolute path the script takes as one field: plain, in the wire
/// spelling (`/srv/x`, or `C:/x` on Windows), with no `.` or `..` step.
fn remote_path(path: &str) -> bool {
    plain(path)
        && hide_platform::path::is_wire_absolute(path)
        && !path.split('/').any(|part| part == "." || part == "..")
}

/// A field the script reads whole: no tab, no line end, no control
/// character, never empty.
fn plain(field: &str) -> bool {
    !field.is_empty() && !field.chars().any(char::is_control)
}

fn send(pipe: &mut dyn Pipe, bytes: &[u8], until: Instant) -> Result<(), EstablishError> {
    pipe.send(bytes, until).map_err(|reason| {
        EstablishError::install(
            hide_node_link::device::InstallStop::Ended,
            format!("The device stopped taking the install: {reason}"),
        )
    })
}

fn step(pipe: &mut dyn Pipe, line: &str, until: Instant) -> Result<Vec<String>, EstablishError> {
    send(pipe, line.as_bytes(), until)?;
    read_step(pipe, until)
}

fn read_step(pipe: &mut dyn Pipe, until: Instant) -> Result<Vec<String>, EstablishError> {
    let line = pipe.line(until).map_err(|stop| match stop {
        Stop::Quiet => EstablishError::install(
            hide_node_link::device::InstallStop::Quiet,
            "The device did not answer the install in time; nothing was started",
        ),
        Stop::Ended(reason) => EstablishError::install(
            hide_node_link::device::InstallStop::Ended,
            format!("The connection ended during the install: {reason}"),
        ),
    })?;
    answer(&line).ok_or_else(|| {
        EstablishError::install(
            hide_node_link::device::InstallStop::Refused,
            format!(
                "The device answered the install with {:?}",
                String::from_utf8_lossy(&line)
            ),
        )
    })
}

fn refusal(fields: &[String]) -> String {
    match fields {
        [kind, reason] if kind == "fail" => reason.clone(),
        other => format!(
            "The device answered an unexpected step: {}",
            other.join(" ")
        ),
    }
}

#[cfg(all(test, unix))]
#[path = "bootstrap_tests.rs"]
mod tests;

#[cfg(all(test, windows))]
#[path = "bootstrap_windows_tests.rs"]
mod windows_tests;
