//! The helper's request loop: JSON lines in, JSON lines out, until the link
//! ends: its input ends, its output fails, or the core falls silent. The
//! input is the SSH channel, so the helper lives exactly as long as the
//! connection that started it (PRD S5.5 D-20).

use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError, TryLockError};

use serde_json::Value;

use crate::error::{ErrorCode, HostError, HostResult};
use crate::protocol::{
    Call, Hello, MachineIdentity, Outcome, PROTOCOL_VERSION, Progress, Request, Response,
    RevisionNow, RootOpened, RootRef,
};
use crate::root::{Root, relative_path};
use crate::{bytes, document, git, index, list, mutate, save, worktrees};
use hide_node_link::liveness::{Liveness, PING_LINE};
use hide_node_link::process::{GroupEnd, LeftRunning, LineInput, ProcessStart};

/// Requests the helper works on at once; the core also admits at most this
/// many per device, so the helper never queues behind itself.
pub const CONCURRENCY: usize = 4;

/// Link control requests (`Call::is_control`: a greeting, a pane's proof
/// answer or stream, a link stream) the helper works on at once, on
/// workers of their own, so they never wait behind machine calls; the core
/// admits as many.
pub const CONTROL_CONCURRENCY: usize = 4;

/// Background work (`Call::is_background`: a device's Git watch, which is
/// held for as long as a window is open, a session watch, held while a
/// stopped turn waits for its record, a background fetch, held up to a
/// minute, and an account's sign-in, held while the operator signs in) the
/// helper works on at once, on workers of their own, so it never
/// takes a machine call's worker; the core runs at most one of each per
/// device and admits as many.
pub const BACKGROUND_CONCURRENCY: usize = 4;

/// The core's engine asking the node's pane holders (`Call::is_pane`: a
/// start, which waits for its holder, and the pane watch, held for as long
/// as the engine runs), on workers of their own, so they never take a
/// machine call's worker nor wait behind one; the core admits as many.
pub const PANE_CONCURRENCY: usize = hide_node_link::holders::PANE_LANE;

/// Runs of a command line a wait names (`Call::is_run`), which may each last
/// up to an hour, on workers of their own, so they never take a machine
/// call's worker nor wait behind one; the core starts at most as many per
/// machine (`hide_node_link::run::RUN_LANE`).
pub const RUN_CONCURRENCY: usize = hide_node_link::run::RUN_LANE;

/// How long a link's end waits for the attachment writes it found under way
/// (at most one 20 MiB file each, a write of milliseconds) before the node
/// goes on to exit with them.
const STAGING_SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

/// Requests waiting for a worker. The core admits at most [`CONCURRENCY`]
/// at once, so this fills only behind calls the core stopped waiting for; a
/// request past it is answered busy, and the reader never waits, so a cancel
/// or the end of input is always read.
const QUEUED: usize = 32;

/// A request line longer than this is refused without being parsed: a save
/// carries at most the 16 MiB editable size, as JSON-escaped text.
const MAX_REQUEST_BYTES: usize = 40 * 1024 * 1024;

/// A node's terminal service as this loop reaches it. The service lives in
/// `hide-node`, which depends on this crate, so the node role hands it in
/// (PRD core-host-node-terminal D-18): terminal lines from the core go to
/// [`Terminals::line`] as they are read, never behind a request, and the
/// service's own lines go out between the answers.
pub trait Terminals: Send + Sync {
    /// The installation the node is ([`crate::kit::Installation`]): the one
    /// value its panes take their name from and its link's services judge
    /// its hooks by.
    fn installation(&self) -> &crate::kit::Installation;
    /// Starts the service over the node's own pane holders,
    /// and answers those holders for the core's own engine (PRD
    /// engine-bundle-3-core-owns D-22); asked again, it answers the same
    /// holders.
    fn start_holders(&self) -> Result<Arc<dyn hide_node_link::holders::PaneHolders>, String> {
        Err("This node's terminals cannot run pane holders".to_owned())
    }
    /// One terminal line from the core, its newline removed.
    fn line(&self, line: &[u8]);
    /// The next line to send up, newline included, waiting for one; `None`
    /// once [`Terminals::stop`] was called.
    fn next_up(&self) -> Option<Vec<u8>>;
    /// The link is gone: every session ends and [`Terminals::next_up`]
    /// answers `None`.
    fn stop(&self);
}

pub fn serve(
    input: impl Read,
    output: impl Write + Send + 'static,
    end: LinkEnd,
) -> io::Result<()> {
    serve_in(input, output, Env::of_process(), Services::none(end))
}

/// [`serve`] with the node's terminal service, for a device's helper whose
/// process is its link (`LinkEnd::Process`).
pub fn serve_with_terminals(
    input: impl Read,
    output: impl Write + Send + 'static,
    terminals: &dyn Terminals,
) -> io::Result<()> {
    serve_with(
        input,
        output,
        Services {
            end: LinkEnd::Process,
            terminals: Some(terminals),
            checkout_callers: false,
            opened_roots: None,
            browser: None,
            // A device's helper serves its core for the helper's whole life,
            // and keeps its worktree facts across its restarts.
            worktree_facts: hide_platform::host::home_dir().ok().map(|home| {
                hide_kit::layout::worktree_facts(&hide_kit::layout::state_dir_from_process(&home))
            }),
            panes: None,
        },
    )
}

/// How a node ends its link once the link is gone while a read or a write
/// of it may still wait (the core fell silent, or a write failed): a dead
/// connection returns neither, so the link ends by ending the connection
/// under them.
pub enum LinkEnd {
    /// The process is the link (`hided node serve` on its standard input
    /// and output, which no thread of it can end): the link's end steps
    /// run, its pane ownership let go with them, and the process exits.
    Process,
    /// Shuts the link's connection, so its blocked read returns the end and
    /// its blocked writes fail, as `hide_platform::ipc::ShutdownHandle`
    /// does on every system; the node also shuts it once its link ended
    /// any other way.
    Shut(Box<dyn Fn() + Send + Sync>),
}

/// What a node serves on its link besides its files and machine work.
pub struct Services<'a> {
    /// How the node ends its link once the link is gone; every link has
    /// one.
    pub end: LinkEnd,
    /// The node's terminal service.
    pub terminals: Option<&'a dyn Terminals>,
    /// Whether a caller in no pane is proved by its working directory
    /// instead, as the core's own machine proves one: the screen machine's
    /// node, whose agents' tools may run outside any pane. A device the
    /// core dialed proves pane callers only.
    pub checkout_callers: bool,
    /// Where the checkout roots the core opened on this node are kept: the
    /// screen machine's node, whose own screens read files under them
    /// without the core (PRD core-host-node-remote-core D-05).
    pub opened_roots: Option<&'a OpenedRoots>,
    /// The browser gateway of the node's desktop window, which its core
    /// asks for capabilities: a node that dialed its core (PRD
    /// core-host-node-remote-core B4, B13, B15). Every other node refuses
    /// the ask.
    pub browser: Option<&'a dyn crate::browser_gateway::BrowserGateway>,
    /// Where the node keeps what it measured of each repository's worktrees
    /// beyond this link (`hide_kit::layout::worktree_facts`), so a node
    /// that restarted or linked again measures only the worktrees that
    /// moved; none keeps them for this link only.
    pub worktree_facts: Option<PathBuf>,
    /// The pane holders of a node that outlives its links, already owned
    /// (a guest's node, PRD device-connect-iroh D-77 (5)): this link asks
    /// them and leaves their ownership as it found it when it ends. `None`
    /// for a node whose link starts its holders and whose ownership ends
    /// with that link.
    pub panes: Option<crate::pane_holders::PaneSlot>,
}

/// The checkout roots a node's core opened on it over one link, which are
/// the checkouts the core's catalog carries for this machine. Capped; past
/// the cap a root is not kept, and the screen asks the core for its files.
pub struct OpenedRoots {
    roots: Mutex<Vec<String>>,
    /// Whether a root past the cap was left out and logged.
    full: std::sync::atomic::AtomicBool,
    /// Told every roots list a newly kept root makes, in order.
    changed: RootsChanged,
}

/// Hears the roots list each time a root is kept.
type RootsChanged = Box<dyn Fn(&[String]) + Send + Sync>;

impl OpenedRoots {
    /// The most roots kept.
    pub const CAP: usize = 256;

    /// None opened yet; `changed` is told the list each time a root is
    /// kept, under the list's lock, so it hears every list in order.
    pub fn telling(changed: impl Fn(&[String]) + Send + Sync + 'static) -> Self {
        Self {
            roots: Mutex::new(Vec::new()),
            full: std::sync::atomic::AtomicBool::new(false),
            changed: Box::new(changed),
        }
    }

    /// Keeps `root`, which the core opened on this link.
    pub fn record(&self, root: &str) {
        let mut roots = lock(&self.roots);
        if roots.iter().any(|kept| kept == root) {
            return;
        }
        if roots.len() < Self::CAP {
            roots.push(root.to_owned());
            (self.changed)(&roots);
            return;
        }
        drop(roots);
        if !self.full.swap(true, std::sync::atomic::Ordering::Relaxed) {
            hide_platform::diagnostic!(serde_json::json!({
                "component": "node",
                "kind": "opened_roots.full",
                "cap": Self::CAP,
            }));
        }
    }
}

impl Services<'_> {
    /// Files and machine work only.
    pub fn none(end: LinkEnd) -> Self {
        Self {
            end,
            terminals: None,
            checkout_callers: false,
            opened_roots: None,
            browser: None,
            worktree_facts: None,
            panes: None,
        }
    }
}

/// [`serve`] with what `services` names.
pub fn serve_with(
    input: impl Read,
    output: impl Write + Send + 'static,
    services: Services<'_>,
) -> io::Result<()> {
    serve_in(input, output, Env::of_process(), services)
}

fn serve_in(
    input: impl Read,
    output: impl Write + Send + 'static,
    env: Env,
    services: Services<'_>,
) -> io::Result<()> {
    // A kit step still running when this link ends stops with it, and so
    // does none of the next link's (a node that dials its core again). The
    // Hide AI backends the core asked for over this link end with it too,
    // so a core that links again never finds a resident provider process of
    // the link before it.
    // The installation is its terminals' (`Terminals::installation`); a
    // link with none installs nothing.
    let install = services
        .terminals
        .map(|terminals| terminals.installation().clone())
        .unwrap_or_default();
    let env = Env {
        install,
        stop: Arc::default(),
        ai: Arc::default(),
        runs: Arc::default(),
        ..env
    };
    // A start's prompt file left by a line that never ran, from before this
    // node started, is finished.
    crate::prompt_files::sweep(env.state.as_deref());
    let env = match services.worktree_facts {
        Some(folder) => Env {
            worktrees: Arc::new(worktrees::Measured::kept_in(folder)),
            ..env
        },
        None => env,
    };
    let resident_panes = services.panes.is_some();
    let env = match services.panes {
        Some(panes) => Env { panes, ..env },
        None => env,
    };
    let terminals = services.terminals;
    let opened_roots = services.opened_roots;
    let end = services.end;
    // When the core was last heard, and the link's watch and pinger
    // (`hide_node_link::liveness`); a failed write tells the watch.
    let liveness = Arc::new(Liveness::new());
    let link_output = Arc::new(Mutex::new(LinkOutput {
        output,
        liveness: Arc::clone(&liveness),
    }));
    let mut input = io::BufReader::new(LinkInput {
        input,
        liveness: &liveness,
    });
    start_pinger(&link_output, &liveness)?;
    let output = &*link_output;
    let browser = services.browser;
    let staging = crate::attachments::Staging::new(env.state.as_deref(), env.home.as_deref());
    // The calls handed to a worker and not yet answered, each with whether
    // it was asked to stop; the reader enters one before handing it over, so
    // a cancel that arrives first still reaches it.
    let running: Mutex<HashMap<u64, bool>> = Mutex::new(HashMap::new());
    let panes = crate::panes::Panes::new()
        .with_checkout_callers(services.checkout_callers)
        .with_install(&env.install);
    let panes = match &env.home {
        Some(home) => panes.with_accounts(home.clone(), env.state.clone()),
        None => panes,
    };
    // Where a pane's `hide` on this machine finds the node's bootstrap
    // socket; read once, so every start of the service agrees.
    let bridges = hide_platform::host::home_dir().map(|home| {
        hide_kit::layout::workspace_bridges(&hide_kit::layout::state_dir_from_process(&home))
    });
    let (sender, receiver) = mpsc::sync_channel::<Request>(QUEUED);
    let (control_sender, control_receiver) = mpsc::sync_channel::<Request>(QUEUED);
    let (background_sender, background_receiver) = mpsc::sync_channel::<Request>(QUEUED);
    let (pane_sender, pane_receiver) = mpsc::sync_channel::<Request>(QUEUED);
    let (run_sender, run_receiver) = mpsc::sync_channel::<Request>(QUEUED);
    // Only the workers hold the receivers. A worker stops when its answer
    // cannot be written, which means the SSH channel is gone; once the last
    // one of a lane has stopped, the next request's send fails and the
    // helper exits.
    let receiver = Arc::new(Mutex::new(receiver));
    let control_receiver = Arc::new(Mutex::new(control_receiver));
    let background_receiver = Arc::new(Mutex::new(background_receiver));
    let pane_receiver = Arc::new(Mutex::new(pane_receiver));
    let run_receiver = Arc::new(Mutex::new(run_receiver));
    // The link's end steps, run once, by whichever finds the end first: the
    // request loop once its input ended, or the watch of a node whose
    // process is its link, which exits after them.
    let stopped = std::sync::Once::new();
    let stop_link = || {
        stopped.call_once(|| {
            // The connection is gone: the terminal sessions end with it, so
            // no attach child outlives the link that asked for it (D-20,
            // B20).
            if let Some(terminals) = terminals {
                terminals.stop();
            }
            // A request staged in part goes with the link, a file being
            // written once it is.
            staging.end();
            // A kit step still running ends its child rather than keep the
            // helper alive after it, and the pane service ends its listener
            // and streams so the scope can close.
            env.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            env.runs.close();
            // A resident node's ownership of its panes is the node's, not
            // this link's.
            if !resident_panes {
                env.panes.close();
            }
            panes.stop();
            // A node whose process is its link exits right after this, so a
            // write the end found under way is waited for, with its file's
            // removal, rather than killed with its file on disk.
            if !staging.settle(STAGING_SETTLE) {
                hide_platform::diagnostic!(serde_json::json!({
                    "component": "node",
                    "kind": "attachments.unsettled",
                }));
            }
        });
    };
    // The link's watch runs until every other thread of the link ended, so
    // a write still stuck on a dead connection ends with the link.
    let result =
        std::thread::scope(|watching| {
            watching.spawn(|| watch_link(&liveness, &end, &stop_link, &panes));
            let _ending = Ending(&liveness);
            std::thread::scope(|scope| {
                if let Some(terminals) = terminals {
                    scope.spawn(move || {
                        // One line per turn of the output lock, so an answer waits
                        // behind at most one terminal line.
                        while let Some(line) = terminals.next_up() {
                            if write_raw(output, &line).is_err() {
                                terminals.stop();
                                return;
                            }
                        }
                    });
                }
                let lanes = std::iter::repeat_n(&receiver, CONCURRENCY)
                    .chain(std::iter::repeat_n(&control_receiver, CONTROL_CONCURRENCY))
                    .chain(std::iter::repeat_n(
                        &background_receiver,
                        BACKGROUND_CONCURRENCY,
                    ))
                    .chain(std::iter::repeat_n(&pane_receiver, PANE_CONCURRENCY))
                    .chain(std::iter::repeat_n(&run_receiver, RUN_CONCURRENCY));
                for receiver in lanes {
                    let receiver = Arc::clone(receiver);
                    let panes = &panes;
                    let bridges = &bridges;
                    let env = &env;
                    let running = &running;
                    let staging = &staging;
                    scope.spawn(move || {
                loop {
                    let next = receiver.lock().unwrap_or_else(PoisonError::into_inner).recv();
                    let Ok(request) = next else {
                        return;
                    };
                    let id = request.id;
                    let outcome = match request.call {
                        call if !call.answered_by_device() => Err(HostError::new(
                            ErrorCode::Unsupported,
                            "A device does not answer this request; the core's own node does",
                        )),
                        // The node's holders, started once, run its panes,
                        // and its pane requests reach them. A pane's `hide`
                        // is proved by the holders' records from then on,
                        // answered with the bootstrap socket it asks on.
                        Call::HoldersStart => match (terminals, bridges) {
                            (Some(terminals), Ok(bridges)) => terminals
                                .start_holders()
                                .map_err(|message| HostError::new(ErrorCode::Io, message))
                                .and_then(|holders| {
                                    env.panes.fill(holders);
                                    panes.start(scope, output, bridges, env.panes.clone())
                                })
                                .and_then(to_value),
                            (None, _) => Err(HostError::new(
                                ErrorCode::Unsupported,
                                "This node runs no terminal service",
                            )),
                            (_, Err(error)) => {
                                Err(HostError::new(ErrorCode::Io, error.to_string()))
                            }
                        },
                        Call::PaneProofAnswer { request, answer } => {
                            panes.answer_proof(request, answer)
                        }
                        Call::PaneInspect { pane_id } => panes.inspect(&pane_id).and_then(to_value),
                        Call::StreamWrite { stream, data } => panes.write_stream(stream, &data),
                        Call::StreamClose { stream } => panes.close_stream(stream),
                        Call::StageAttachment {
                            request,
                            index,
                            count,
                            file,
                        } => staging
                            .stage(&request, index, count, &file)
                            .map(Value::from)
                            .map_err(|reason| HostError::new(ErrorCode::Io, reason)),
                        Call::RemoveAttachments { request } => staging
                            .remove(&request)
                            .map(|()| Value::Null)
                            .map_err(|reason| HostError::new(ErrorCode::Io, reason)),
                        Call::AttachmentBytes {
                            name,
                            offset,
                            length,
                        } => staging.read(&name, offset, length).and_then(to_value),
                        // On a machine lane: it waits on the gateway's answer.
                        Call::BrowserGateway { scope, relay } => match browser {
                            Some(browser) => browser
                                .capability(&scope, relay)
                                .map_err(|reason| HostError::new(ErrorCode::Unsupported, reason)),
                            None => Err(crate::browser_gateway::unreached()),
                        },
                        Call::RootOpen { root } => {
                            let opened = handle_in(Call::RootOpen { root: root.clone() }, env);
                            if opened.is_ok()
                                && let Some(roots) = opened_roots
                            {
                                roots.record(&root);
                            }
                            opened
                        }
                        call => handle_with_progress(call, env, &mut |report| {
                            write_line(
                                output,
                                &Progress {
                                    progress: id,
                                    report,
                                },
                            )
                            .is_ok()
                                && lock(running).get(&id) == Some(&false)
                        }),
                    };
                    lock(running).remove(&id);
                    let response = Response {
                        id,
                        outcome: match outcome {
                            Ok(value) => Outcome::Ok(value),
                            Err(error) => Outcome::Error(error),
                        },
                    };
                    if write_line(output, &response).is_err() {
                        return;
                    }
                }
            });
                }
                drop(receiver);
                drop(control_receiver);
                drop(background_receiver);
                drop(pane_receiver);
                drop(run_receiver);
                let result = read_requests(
                    &mut input,
                    [
                        &sender,
                        &control_sender,
                        &background_sender,
                        &pane_sender,
                        &run_sender,
                    ],
                    output,
                    &running,
                    terminals,
                    &env.runs,
                );
                // A link its watch ended says why.
                let result = match liveness.gone() {
                    Some(gone) => Err(gone.error("the core")),
                    None => result,
                };
                drop(sender);
                drop(control_sender);
                drop(background_sender);
                drop(pane_sender);
                drop(run_sender);
                stop_link();
                // What the core asked before its input ended is answered while the
                // link carries it, and written before this returns, since a node
                // whose process is its link exits then; on a link that carries
                // nothing, the watch ends the writes still waiting.
                result
            })
        });
    // The link's connection ends with it, whichever end ended it.
    if let LinkEnd::Shut(shut) = &end {
        shut();
    }
    panes.remove_folder();
    result
}

/// Watches the link until it ends (`Liveness::watch`), and ends a link
/// found gone its owner's way (`LinkEnd`).
fn watch_link(
    liveness: &Liveness,
    end: &LinkEnd,
    stop_link: &(impl Fn() + Sync),
    panes: &crate::panes::Panes,
) {
    liveness.watch(|gone| match end {
        // Its standard error is the same dead connection, where a record
        // could hold the exit; the core records the link's end.
        LinkEnd::Process => {
            stop_link();
            panes.remove_folder();
            std::process::exit(1);
        }
        LinkEnd::Shut(shut) => {
            hide_platform::diagnostic!(serde_json::json!({
                "component": "node",
                "kind": "link.gone",
                "reason": gone.error("the core").to_string(),
            }));
            shut();
        }
    });
}

/// Ends a link's liveness when dropped, on a panic's unwind too, so the
/// link's watch and pinger never outlive it.
struct Ending<'a>(&'a Liveness);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Where this machine shows the Windows PC's drives, for `Hello` and for a
/// core's own device row: none on a machine that is not a WSL distribution,
/// and none, logged, on one whose `/etc/wsl.conf` cannot be read or names
/// no usable root, so a pasted Windows path stays as typed rather than
/// becoming a guess.
pub fn windows_drives() -> Option<String> {
    match hide_platform::host::windows_drives() {
        Ok(root) => Some(root),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::Unsupported
            ) =>
        {
            None
        }
        Err(error) => {
            hide_platform::diagnostic!(serde_json::json!({
                "component": "node",
                "kind": "windows_drives.unreadable",
                "error": error.to_string(),
            }));
            None
        }
    }
}

/// The link's input as the node reads it: each read of the connection that
/// brings bytes is heard (`Liveness::hear`), so a line still arriving keeps
/// the link alive, once per read under the node's buffer rather than once
/// per line.
struct LinkInput<'a, R> {
    input: R,
    liveness: &'a Liveness,
}

impl<R: Read> Read for LinkInput<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let read = self.input.read(into)?;
        if read > 0 {
            self.liveness.hear();
        }
        Ok(read)
    }
}

/// The link's output as the node writes it: a write that fails tells the
/// link's watch, which ends the link even while the core still writes.
/// Every line is written with one `write_all` under the output's lock
/// (`write_line`, `write_raw`, `crate::panes::write_event`), so a line is
/// never cut by another.
struct LinkOutput<W> {
    output: W,
    liveness: Arc<Liveness>,
}

impl<W> LinkOutput<W> {
    fn failed<T>(&self, written: io::Result<T>) -> io::Result<T> {
        if let Err(error) = &written
            && error.kind() != io::ErrorKind::Interrupted
        {
            self.liveness.fail(error);
        }
        written
    }
}

impl<W: Write> Write for LinkOutput<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.output.write(bytes);
        self.failed(written)
    }

    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let written = self.output.write_all(bytes);
        self.failed(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        let flushed = self.output.flush();
        self.failed(flushed)
    }
}

/// Starts the link's pinger (`Liveness::pinger`) on a thread of its own: it
/// writes a ping only while no other line is being written, since a line
/// being written says as much, and a write stuck on a dead connection holds
/// the output, where the core's own silence limit ends the link. The thread
/// is the link's: it returns once the link ends, and a ping stuck in its
/// write ends with the connection (`LinkEnd`).
fn start_pinger<W: Write + Send + 'static>(
    output: &Arc<Mutex<LinkOutput<W>>>,
    liveness: &Arc<Liveness>,
) -> io::Result<()> {
    let output = Arc::clone(output);
    let liveness = Arc::clone(liveness);
    std::thread::Builder::new()
        .name("node-link-ping".into())
        .spawn(move || {
            liveness.pinger(|| {
                let mut output = match output.try_lock() {
                    Ok(output) => output,
                    Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                    Err(TryLockError::WouldBlock) => return true,
                };
                output
                    .write_all(PING_LINE)
                    .and_then(|()| output.flush())
                    .is_ok()
            });
        })
        .map(drop)
}

/// One whole line, newline included, or what is left of the input when it
/// ends without one; `None` at its end.
fn read_line(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let available = match input.fill_buf() {
            Ok(available) => available,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if available.is_empty() {
            return Ok((!line.is_empty()).then_some(line));
        }
        let (taken, whole) = match available.iter().position(|byte| *byte == b'\n') {
            Some(end) => (end + 1, true),
            None => (available.len(), false),
        };
        line.extend_from_slice(&available[..taken]);
        input.consume(taken);
        if line.len() > MAX_REQUEST_BYTES {
            // The rest of the line cannot be framed; the channel is unusable.
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request line too long",
            ));
        }
        if whole {
            return Ok(Some(line));
        }
    }
}

/// Reads requests and hands each to its lane: `[machine, control,
/// background, pane, run]`.
fn read_requests(
    input: &mut impl BufRead,
    [
        sender,
        control_sender,
        background_sender,
        pane_sender,
        run_sender,
    ]: [&mpsc::SyncSender<Request>; 5],
    output: &Mutex<impl Write>,
    running: &Mutex<HashMap<u64, bool>>,
    terminals: Option<&dyn Terminals>,
    runs: &crate::run::Runs,
) -> io::Result<()> {
    loop {
        let Some(line) = read_line(input)? else {
            return Ok(());
        };
        if line == PING_LINE {
            continue;
        }
        if line.starts_with(hide_node_link::terminal::TERMINAL_LINE_PREFIX) {
            // A node without the service never answered `terminals_start`,
            // so the core sends it no terminal line; one that arrives anyway
            // has no pane to reach.
            if let Some(terminals) = terminals {
                terminals.line(line.trim_ascii_end());
            }
            continue;
        }
        let request: Request = match serde_json::from_slice(&line) {
            Ok(request) => request,
            Err(error) => {
                let id = serde_json::from_slice::<Value>(&line)
                    .ok()
                    .and_then(|value| value.get("id").and_then(Value::as_u64))
                    .unwrap_or(0);
                write_line(
                    output,
                    &Response {
                        id,
                        outcome: Outcome::Error(HostError::new(
                            ErrorCode::InvalidRequest,
                            format!("The helper could not read the request: {error}"),
                        )),
                    },
                )?;
                continue;
            }
        };
        // A cancel is answered here, never queued behind the call it stops,
        // which may hold a worker for as long as it runs.
        if let Call::Cancel { request: target } = request.call {
            if let Some(cancelled) = lock(running).get_mut(&target) {
                *cancelled = true;
            }
            write_line(
                output,
                &Response {
                    id: request.id,
                    outcome: Outcome::Ok(Value::Null),
                },
            )?;
            continue;
        }
        let id = request.id;
        // An id still in flight would share its entry, and one ending would
        // take the other's cancel with it.
        if lock(running).contains_key(&id) {
            write_line(
                output,
                &Response {
                    id,
                    outcome: Outcome::Error(HostError::new(
                        ErrorCode::InvalidRequest,
                        "A request with this id is still running",
                    )),
                },
            )?;
            continue;
        }
        lock(running).insert(id, false);
        let lane = if request.call.is_control() {
            control_sender
        } else if request.call.is_background() {
            background_sender
        } else if request.call.is_pane() {
            pane_sender
        } else if request.call.is_run() {
            run_sender
        } else {
            sender
        };
        // A run read off the link waits for a worker as queued, so that its
        // stop, which overtakes it on the control lane, keeps it from
        // starting (`Call::RunStop`).
        let queued = match &request.call {
            Call::RunLine { run, .. } => {
                runs.queue(run);
                Some(run.clone())
            }
            _ => None,
        };
        match lane.try_send(request) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => {
                if let Some(run) = &queued {
                    runs.unqueue(run);
                }
                lock(running).remove(&id);
                write_line(
                    output,
                    &Response {
                        id,
                        outcome: Outcome::Error(HostError::new(
                            ErrorCode::Busy,
                            "The device is working on as many requests as it holds",
                        )),
                    },
                )?;
            }
            Err(mpsc::TrySendError::Disconnected(_)) => return Ok(()),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_line(output: &Mutex<impl Write>, line: &impl serde::Serialize) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(line).map_err(io::Error::other)?;
    bytes.push(b'\n');
    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
    output.write_all(&bytes)?;
    output.flush()
}

fn write_raw(output: &Mutex<impl Write>, line: &[u8]) -> io::Result<()> {
    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
    output.write_all(line)?;
    output.flush()
}

fn to_value(value: impl serde::Serialize) -> HostResult<Value> {
    serde_json::to_value(value).map_err(|error| {
        HostError::new(
            ErrorCode::Io,
            format!("The answer could not be encoded: {error}"),
        )
    })
}

/// A repository path from the core. Only an absolute path names a folder on
/// this machine; anything else is refused before Git sees it.
fn absolute(path: &str) -> HostResult<std::path::PathBuf> {
    crate::root::native_absolute(path)
        .ok_or_else(|| HostError::new(ErrorCode::InvalidPath, "A repository path must be absolute"))
}

/// The agents whose session files the core reads by path.
static SESSION_FILE_AGENTS: std::sync::LazyLock<Vec<hide_session::Agent>> =
    std::sync::LazyLock::new(|| hide_session::Agent::supported().collect());

/// The accounts this node reads sessions in: each agent's default account
/// under its home and each profile's (`crate::profiles::session_accounts`).
/// A session is read in no other place (PRD agent-profiles D-36).
fn accounts(env: &Env, missing: &str) -> HostResult<std::sync::Arc<hide_session::Accounts>> {
    let home = env.home(missing)?;
    Ok(crate::profiles::session_accounts(
        env.state.as_deref(),
        &home,
    ))
}

/// A session file the core names, refused unless it lies in one of `agents`'
/// session folders in an account this machine registered, answered with
/// every link resolved.
fn session_file(env: &Env, agents: &[hide_session::Agent], path: &str) -> HostResult<PathBuf> {
    let path = absolute(path)?;
    let accounts = accounts(env, "sessions_home_unavailable")?;
    hide_session::inside_session_root(&accounts, agents, &path).map_err(|refusal| match refusal {
        hide_session::RootRefusal::Unsupported | hide_session::RootRefusal::Outside => {
            HostError::new(ErrorCode::OutsideRoot, "session_outside_roots")
        }
        hide_session::RootRefusal::Missing => HostError::new(ErrorCode::Io, "session_file_missing"),
        hide_session::RootRefusal::Unreadable => {
            HostError::new(ErrorCode::Io, "session_unreadable")
        }
    })
}

fn session_read<T: serde::Serialize>(
    env: &Env,
    path: &str,
    scope: Option<&hide_session::SessionReadScope>,
    read: impl FnOnce(&Path) -> Result<T, String>,
) -> HostResult<serde_json::Value> {
    let path = session_file(env, &SESSION_FILE_AGENTS, path)?;
    let accounts = accounts(env, "sessions_home_unavailable")?;
    let agent = session_file_agent(&accounts, &path)?;
    if !agent.is_jsonl() {
        return Err(HostError::new(
            ErrorCode::Unsupported,
            "session_raw_lines_unsupported",
        ));
    }
    to_value(
        hide_session::read_session_file(&accounts, agent, &path, scope, || read(&path))
            .map_err(|reason| HostError::new(ErrorCode::Io, reason))?,
    )
}

/// A folder the core names for agy on this machine: its wire spelling, or
/// the native one a checkout path the engine reported keeps.
fn antigravity_folder(path: &str) -> Option<PathBuf> {
    crate::root::native_absolute(path)
}

/// This machine's accounts with agy read in `account` alone, the one the
/// forked pane runs in.
fn antigravity_fork_accounts(
    env: &Env,
    account: &hide_agent_adapter::AccountKey,
) -> HostResult<hide_session::Accounts> {
    accounts(env, "antigravity_fork_home_unavailable")?
        .reading(hide_session::Agent::Antigravity, account)
        .map_err(antigravity_fork_refusal)
}

/// The checkout an agy fork is looked for in, as agy's index names it.
fn antigravity_fork_cwd(cwd: &str) -> HostResult<PathBuf> {
    antigravity_folder(cwd)
        .and_then(|cwd| hide_platform::fs::identity::canonical(&cwd).ok())
        .ok_or_else(|| HostError::new(ErrorCode::InvalidPath, "session_route_cwd_unconfirmed"))
}

fn session_file_agent(
    accounts: &hide_session::Accounts,
    path: &Path,
) -> HostResult<hide_session::Agent> {
    SESSION_FILE_AGENTS
        .iter()
        .copied()
        .find(|agent| hide_session::inside_session_root(accounts, &[*agent], path).is_ok())
        .ok_or_else(|| HostError::new(ErrorCode::OutsideRoot, "session_outside_roots"))
}

fn project_facts(path: &str) -> HostResult<hide_project::ProjectFacts> {
    let path = crate::root::native_absolute(path)
        .ok_or_else(|| HostError::new(ErrorCode::InvalidPath, "A project path must be absolute"))?;
    hide_project::facts(&path)
        .map(crate::catalog::wire_facts)
        .map_err(|error| match error {
            hide_project::ResolveError::MissingPath(_) => {
                HostError::new(ErrorCode::NotFound, error.to_string())
            }
            other => HostError::new(ErrorCode::Io, other.to_string()),
        })
}

/// The checkout root the core names, opened as this machine spells it.
fn root_path(path: &str) -> HostResult<PathBuf> {
    crate::root::native_absolute(path).ok_or_else(|| {
        HostError::new(
            ErrorCode::InvalidPath,
            "A checkout root must be an absolute path",
        )
    })
}

fn open_root(root: &RootRef) -> HostResult<Root> {
    Root::open_pinned(&root_path(&root.path)?, root.identity)
}

/// The `label_transcript` answer for the transcripts of `accounts`, read in
/// the account the request names; the message of a refusal is the stable
/// reason code, never a path or transcript text.
pub fn label_transcript(
    accounts: &hide_session::Accounts,
    request: &hide_session::label_transcript::LabelTranscriptRequest,
) -> HostResult<Value> {
    let transcript =
        hide_session::label_transcript::read(accounts, request).map_err(session_refusal)?;
    to_value(transcript)
}

/// A session reader's refusal, its stable reason code as the message: a
/// read that met the agent writing is busy, which keeps what an earlier read
/// proved, and every other refusal says why the read cannot answer.
fn session_refusal(refusal: hide_session::ReadRefusal) -> HostError {
    let code = match &refusal {
        hide_session::ReadRefusal::InMotion(_) => ErrorCode::Busy,
        hide_session::ReadRefusal::Refused(reason) => match reason.as_str() {
            "session_file_missing" => ErrorCode::NotFound,
            hide_session::account::ACCOUNT_UNREGISTERED => ErrorCode::OutsideRoot,
            hide_session::session_carry::MISSING => ErrorCode::NotFound,
            hide_session::session_carry::UNSUPPORTED => ErrorCode::Unsupported,
            hide_session::session_carry::TOO_LARGE => ErrorCode::TooLarge,
            "session_kind_unsupported" | "thread_unsupported" => ErrorCode::Unsupported,
            _ if refusal.is_unread_form() => ErrorCode::Unsupported,
            reason if reason.starts_with("session_capacity:") => ErrorCode::TooLarge,
            _ => ErrorCode::Io,
        },
    };
    HostError::new(code, refusal.reason())
}

/// An agy fork's index read refused: busy while it met agy writing its
/// index, which the fork reads again, and otherwise the fork's reason.
fn antigravity_fork_refusal(refusal: hide_session::ReadRefusal) -> HostError {
    let code = match refusal {
        hide_session::ReadRefusal::InMotion(_) => ErrorCode::Busy,
        hide_session::ReadRefusal::Refused(_) => ErrorCode::Io,
    };
    HostError::new(code, refusal.reason())
}

/// One page of a pane's thread, read where its session is: ACP updates and
/// cursors, never a path.
pub fn session_thread(
    accounts: &hide_session::Accounts,
    request: &hide_session::thread::ThreadRequest,
) -> HostResult<Value> {
    let page =
        hide_session::thread::read_pane_thread(accounts, request).map_err(session_refusal)?;
    to_value(page)
}

/// Local and remote activity share this path-free, metadata-only answer.
pub fn session_activity(
    accounts: &hide_session::Accounts,
    request: &hide_session::session_activity::SessionActivityRequest,
) -> HostResult<Value> {
    let activity =
        hide_session::session_activity::read(accounts, request).map_err(session_refusal)?;
    to_value(activity)
}

/// What a node answers from besides the request: the account home its
/// sessions, kit and Home folder live in, and where its kit's parts come
/// from. A helper reads them from its process once; the core's own node is
/// given the home the core was configured with, so a daemon running with a
/// private home never answers from the operator's.
#[derive(Clone, Debug)]
pub struct Env {
    pub home: Option<PathBuf>,
    /// The installation this node is ([`crate::kit::Installation`]).
    pub install: crate::kit::Installation,
    /// The shell this account starts a pane with, and the variables Hide's
    /// shell integration replaces and gives back.
    pub shell: crate::shell_integration::UserShell,
    /// Raised when the node's owner goes away: a kit step still running
    /// ends the child it waits on, and no further part starts.
    pub stop: Arc<AtomicBool>,
    /// The background AI backends this node keeps for its core.
    pub ai: Arc<crate::ai::Backends>,
    /// The label generator locks this node's core took, released when the
    /// last copy of the environment is dropped: with the link it served.
    pub label_locks: Arc<crate::label_lock::LabelLocks>,
    /// The runs of command lines this node's core's waits have going
    /// (`Call::RunLine`), each ended by `Call::RunStop` or with the node.
    pub runs: Arc<crate::run::Runs>,
    /// What this node last measured of each repository's worktrees, which a
    /// read of the same repository reuses for a worktree whose inputs did
    /// not move.
    pub worktrees: Arc<worktrees::Measured>,
    /// The account's state folder, where View feedback screenshots are
    /// staged and letter attachments placed (`crate::feedback`).
    pub state: Option<PathBuf>,
    /// The node's pane holders, once it runs them for the core's own engine
    /// (`Call::Pane`, `Call::PaneWatch`).
    pub panes: crate::pane_holders::PaneSlot,
    /// The node's own program, whose `hide` beside it runs a start that a
    /// profile or a first input rides (`hide agent exec`): the running
    /// executable, or a test's stand-in.
    pub program: Option<PathBuf>,
}

/// How this node runs a Hide AI backend's profile: as a start of it runs
/// here (`profiles::ai_run`), the built-in default as the agent always has.
fn ai_run(env: &Env, spec: &hide_node_link::ai::BackendSpec) -> HostResult<hide_ai::ItemRun> {
    match &spec.profile {
        None => Ok(hide_ai::ItemRun::default()),
        Some(profile) => crate::profiles::ai_run(env, spec.provider.agent(), profile),
    }
}

/// The AI backends a node answering for this process keeps, shared by every
/// request it serves.
fn process_ai() -> Arc<crate::ai::Backends> {
    static BACKENDS: std::sync::OnceLock<Arc<crate::ai::Backends>> = std::sync::OnceLock::new();
    Arc::clone(BACKENDS.get_or_init(Arc::default))
}

/// Where a node's install kit takes its parts from, which decides the
/// target it installs into.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum KitPlace {
    /// A device's helper Hide installed under a helper root: the root and
    /// build the running executable sits in ([`KitPlace::installed`]). Each
    /// connection's pass points `current` at its build and removes the
    /// others no process runs, since the connection placed them
    /// (`kit::remove_builds`).
    Installed { root: PathBuf, version: String },
    /// A build Hide placed in one of the account's install roots that runs
    /// as a core or a node, as a login item's core runs it
    /// (`~/.hide/core/<16 hex>/hided`, or `~/.hide/host-helper/<16 hex>/hided`
    /// for a core moved before 1.2.0; `kit::placed_build`): the kit
    /// installs from `<root>/current`, which it points at this build, and
    /// removes no build, since the core update keeps the one it may go back
    /// to (`kit::adopt_build`).
    Build { root: PathBuf, version: String },
    /// A guest's node, run from that guest's install root on another
    /// machine's account (PRD device-connect-iroh D-77 (2), (4)): the kit
    /// installs the hook entries and the agents' pieces from
    /// `<root>/current`, which it points at this build, and nothing else of
    /// the account (`hide_kit::guest_target`). The host's Hide places and
    /// removes the builds.
    Guest { root: PathBuf, version: String },
    /// The resources folder of the desktop package the node runs from
    /// (`hide_kit::bundled_kit_dir`).
    Bundled(PathBuf),
    /// A node whose panes name the account's own Hide, which keeps the hook
    /// entries that act in them: the folder a split left (PRD
    /// device-connect-iroh D-46, `kit::Installation::left_by_split`). Its kit
    /// keeps nothing and writes nothing; its report reads every part as that
    /// Hide's (`hide_kit::kept_elsewhere_target`).
    KeptByAccount,
    /// A development or standalone daemon, which installs nothing
    /// (`hide_kit::STANDALONE_REASON`).
    Standalone,
}

impl KitPlace {
    /// Where the kit of a device's helper at `executable` takes its parts
    /// from: the helper root and build of `<root>/<16 hex>/hided`, the
    /// folder every install of a build into a helper root makes. Any other
    /// copy, such as one a developer started by hand, installs nothing.
    pub fn installed(executable: &Path) -> Self {
        match crate::kit::build_layout(executable) {
            Some((root, version)) => Self::Installed { root, version },
            None => Self::Standalone,
        }
    }

    /// Where the kit of a core's own node, or of a node that dialed its
    /// core, takes its parts from, read from the program it runs and the
    /// account `home` it installs into: a desktop package, or a build Hide
    /// placed in one of that account's install roots
    /// (`hide_kit::layout::placed_roots`). Any other copy, a Cargo build
    /// directory among them, installs nothing, because a hook that names a
    /// folder the next build deletes fails every session after it (the
    /// 2026-09-10 hook incident).
    pub fn of_program(executable: &Path, home: Option<&Path>) -> Self {
        if let Some(kit_dir) = hide_kit::bundled_kit_dir(executable) {
            return Self::Bundled(kit_dir);
        }
        match home.and_then(|home| crate::kit::placed_build(executable, home)) {
            Some((root, version)) => Self::Build { root, version },
            None => Self::Standalone,
        }
    }
}

/// Every variable that moves a folder Hide keeps below the home, or one an
/// agent keeps there by the home alone, somewhere else: Hide's state, the
/// XDG base folders (the agents' config and data, the state Hide falls back
/// to), Claude Code's and Cursor's folders, and zsh's start files
/// and history. A helper started with a home of the node's own
/// (`HIDE_DEV_DEVICE_HOME`) starts with none of them and with each agent's
/// own home variable set inside that home ([`agent_home_variables`]), so
/// whatever the account's environment names, every folder follows that
/// home: hide-node's start scripts apply exactly these, and on Windows also
/// move the per-user folders the system derives from the home.
pub const HOME_FOLDER_VARIABLES: &[&str] = &[
    "HIDE_STATE_DIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "CLAUDE_CONFIG_DIR",
    "CURSOR_CONFIG_DIR",
    "ZDOTDIR",
];

/// Each agent account variable an agent definition marks `isolated_home`,
/// with its default folder below the home, its parts joined by `/`
/// (`CODEX_HOME`, `.codex`). Under a home of the node's own it is set to that
/// folder, made private, rather than cleared: an agent need not take its home
/// from the variables the start step replaces (Codex 0.166 on Windows reads
/// the profile folder Windows keeps for the account, and wrote its trust
/// table into the account's own `config.toml`, 2026-11-04).
pub fn agent_home_variables() -> Vec<(&'static str, String)> {
    hide_agent_adapter::ADAPTERS
        .iter()
        .filter_map(|agent| agent.account_rule())
        .flat_map(|rule| &rule.vars)
        .filter(|var| var.isolated_home)
        .map(|var| {
            let default = var
                .default
                .as_ref()
                .expect("the definition reader gives an isolated variable a default");
            (var.name.as_str(), default.parts.join("/"))
        })
        .collect()
}

impl Env {
    pub fn of_process() -> Self {
        Self::of_variables(&|name| std::env::var_os(name))
    }

    /// [`Env::of_process`] from the caller's variables. The home, and the
    /// kit and state under it, is the one the platform names
    /// ([`hide_platform::host::home_dir_from`]: `HOME` on Unix, `USERPROFILE`
    /// on Windows), which a device's start step replaces with a home of the
    /// node's own, never another variable that still names the account's
    /// (Windows OpenSSH sets `HOME` beside `USERPROFILE`); the state folder
    /// is the one those variables choose below it.
    pub(crate) fn of_variables(variables: hide_platform::host::Variables) -> Self {
        hide_session::environment::initialize();
        let home = hide_platform::host::home_dir_from(variables).ok();
        let text = |name: &str| variables(name).and_then(|value| value.into_string().ok());
        Self {
            state: home.as_deref().map(|home| {
                hide_kit::layout::state_dir(
                    home,
                    text("HIDE_STATE_DIR").as_deref(),
                    text("XDG_STATE_HOME").as_deref(),
                )
            }),
            home,
            install: crate::kit::Installation::default(),
            shell: crate::shell_integration::UserShell::of_process(),
            stop: Arc::default(),
            ai: process_ai(),
            label_locks: Arc::default(),
            runs: Arc::default(),
            worktrees: Arc::default(),
            panes: Default::default(),
            program: std::env::current_exe().ok(),
        }
    }

    /// A node of its own, answering for `home`: it installs no kit and keeps
    /// its own AI backends, which end when the last copy of it is dropped.
    pub fn standalone(home: Option<PathBuf>) -> Self {
        hide_session::environment::initialize();
        Self {
            home,
            install: crate::kit::Installation::default(),
            shell: crate::shell_integration::UserShell::of_process(),
            stop: Arc::default(),
            ai: Arc::default(),
            label_locks: Arc::default(),
            runs: Arc::default(),
            worktrees: Arc::default(),
            state: None,
            panes: Default::default(),
            program: std::env::current_exe().ok(),
        }
    }

    pub(crate) fn home(&self, missing: &str) -> HostResult<PathBuf> {
        self.home
            .clone()
            .ok_or_else(|| HostError::new(ErrorCode::Unsupported, missing))
    }
}

/// Answers one request with this process's environment. Public so the
/// core's tests can drive the exact dispatch the helper runs without a
/// process.
pub fn handle(call: Call) -> HostResult<Value> {
    handle_in(call, &Env::of_process())
}

/// Answers one request for the node whose environment is `env`.
pub fn handle_in(call: Call, env: &Env) -> HostResult<Value> {
    handle_with_progress(call, env, &mut |_| true)
}

/// [`handle_in`] for a caller that hears a long call's progress reports and
/// answers whether it should go on.
pub fn handle_with_progress(
    call: Call,
    env: &Env,
    progress: &mut dyn FnMut(Value) -> bool,
) -> HostResult<Value> {
    static READERS: std::sync::LazyLock<hide_node_link::sessions::ReaderFeatures> =
        std::sync::LazyLock::new(hide_node_link::sessions::ReaderFeatures::implemented);
    hide_node_link::link::check_reader_features(&READERS, &call)?;
    match call {
        Call::Hello => to_value(Hello {
            protocol: PROTOCOL_VERSION,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            // On the wire, so a core on another system joins the engine's
            // worktree folders under it by names (`hide_kit::layout`).
            home: env.home.as_deref().map(crate::root::wire),
            home_real: env
                .home
                .as_deref()
                .and_then(|home| hide_platform::fs::identity::canonical(home).ok())
                .as_deref()
                .map(crate::root::wire),
            machine_identity: match hide_platform::host::machine_id() {
                Ok(id) => MachineIdentity::Available { id },
                Err(error) => MachineIdentity::Unavailable {
                    reason: error.to_string(),
                },
            },
            reader_features: Some(hide_node_link::sessions::ReaderFeatures::implemented()),
            windows_drives: windows_drives(),
        }),
        Call::LabelLock { scope, generator } => env
            .label_locks
            .take(Path::new(&scope), generator)
            .map_err(|error| HostError::new(ErrorCode::Io, error.to_string()))
            .and_then(to_value),
        Call::LabelUnlock { scope, generator } => {
            env.label_locks.release(Path::new(&scope), generator);
            to_value(())
        }
        Call::RootOpen { root } => {
            let opened = Root::open(&root_path(&root)?)?;
            to_value(RootOpened {
                identity: opened.identity(),
            })
        }
        Call::List { root, path } => {
            let root = open_root(&root)?;
            let relative = relative_path(&path)?;
            list::require_directory(root.dir(), &relative)?;
            to_value(list::list(
                root.dir(),
                &relative,
                root.real_path(),
                env.home.as_deref(),
            )?)
        }
        Call::Stamps { root, folders } => {
            let root = open_root(&root)?;
            to_value(list::stamps(root.dir(), &folders)?)
        }
        Call::Bytes {
            root,
            path,
            offset,
            length,
        } => {
            let root = open_root(&root)?;
            to_value(bytes::read(
                root.dir(),
                &relative_path(&path)?,
                offset,
                length,
            )?)
        }
        Call::Index { root, others } => {
            let root = open_root(&root)?;
            let others: Vec<PathBuf> = others
                .iter()
                .filter_map(|other| crate::root::native_absolute(other))
                .collect();
            to_value(index::walk(
                root.dir(),
                root.real_path(),
                env.home.as_deref(),
                &others,
            ))
        }
        Call::OpenDocument { root, path } => {
            let root = open_root(&root)?;
            to_value(document::open(root.dir(), &relative_path(&path)?)?)
        }
        Call::Revision { root, path } => {
            let root = open_root(&root)?;
            to_value(RevisionNow {
                revision: save::current_revision(root.dir(), &relative_path(&path)?)?,
            })
        }
        Call::Project { path } => to_value(project_facts(&path)?),
        Call::CheckoutGit { path } => to_value(worktrees::checkout_git(&absolute(&path)?)?),
        Call::FetchRemote { path } => to_value(worktrees::fetch_remote(&absolute(&path)?)),
        Call::Worktrees {
            path,
            bases,
            base_override,
            remote_default,
            reuse_unchanged,
            remeasure,
        } => to_value(worktrees::read(
            &absolute(&path)?,
            &bases,
            base_override.as_deref(),
            remote_default.as_deref(),
            &env.worktrees,
            if reuse_unchanged {
                worktrees::Remeasure::Moved { named: &remeasure }
            } else {
                worktrees::Remeasure::Every
            },
        )),
        Call::BranchCheck { path, branch } => {
            worktrees::check_new_branch(&absolute(&path)?, &branch)?;
            to_value(())
        }
        Call::Directory { path } => to_value(worktrees::directory(&absolute(&path)?)),
        Call::Registrable {
            path,
            confirmed_outside_home,
        } => {
            let home = env.home("HOME is not set, so no folder can be judged against it")?;
            let home_text = home.to_string_lossy();
            // `~` is this host's home, as a shell on it would read it, in the
            // path and in the confirmation alike.
            let path = crate::register::expand_home(&path, &home_text);
            let confirmed = confirmed_outside_home
                .as_deref()
                .map(|confirmed| crate::register::expand_home(confirmed, &home_text));
            to_value(crate::register::check(
                &path,
                confirmed.as_deref(),
                Path::new(&home),
            )?)
        }
        Call::HomeRetire { keep_empty, settle } => {
            let home =
                env.home("HOME is not set, so the old Home folder has no place to be found")?;
            if !Path::new(&home).is_absolute() {
                return Err(HostError::new(
                    ErrorCode::Unsupported,
                    "HOME is not an absolute path, so the old Home folder has no place to be found",
                ));
            }
            to_value(crate::home::retire(Path::new(&home), keep_empty, settle)?)
        }
        Call::Kit {
            action,
            cli_dir,
            retirement_projects,
        } => crate::kit::handle(action, &cli_dir, &retirement_projects, env),
        Call::ProfileList { values } => to_value(crate::profiles::list(env, values)?),
        Call::ProfileApply {
            change,
            expected_version,
        } => to_value(crate::profiles::apply(env, change, expected_version)?),
        Call::ProfileInstall { profile } => to_value(crate::profiles::install(env, profile)?),
        Call::ProfileLaunch { kind, profile } => {
            to_value(crate::profiles::launch(env, &kind, &profile)?)
        }
        Call::WorktreesRegistered { root } => to_value(
            worktrees::registered(&absolute(&root)?)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason))?,
        ),
        Call::IgnoredRepository { worktree } => to_value(
            worktrees::ignored_repository(&absolute(&worktree)?)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason))?,
        ),
        Call::HomeList { path } => {
            let home = env.home("HOME is not set, so no folder under it can be listed")?;
            to_value(crate::browse::home_list(&path, &home)?)
        }
        Call::ImportableProjects { exclude } => {
            let home = env.home("HOME is not set, so no project under it can be found")?;
            if exclude.len() > crate::importable::EXCLUDE_CAP {
                return Err(HostError::new(
                    ErrorCode::InvalidPath,
                    format!(
                        "{} registered projects were named, more than the {} an answer leaves out",
                        exclude.len(),
                        crate::importable::EXCLUDE_CAP
                    ),
                ));
            }
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| {
                    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
                });
            let variables = |name: &str| match name {
                "HOME" => Some(home.as_os_str().to_owned()),
                _ => std::env::var_os(name),
            };
            let deadline = std::time::Instant::now() + crate::importable::IMPORTABLE_SEARCH_BUDGET;
            let accounts = crate::profiles::session_accounts(env.state.as_deref(), &home);
            to_value(crate::importable::find(
                &home, &accounts, &variables, now, &exclude, deadline,
            ))
        }
        Call::NewFolderTarget { parent, name, kind } => {
            let home = env.home("HOME is not set, so no folder can be judged against it")?;
            to_value(crate::browse::new_folder_target(
                &parent, &name, kind, &home,
            )?)
        }
        Call::AutomationFolder { name } => {
            let home = env.home("HOME is not set, so no automation folder can be made under it")?;
            to_value(crate::project::automation_folder(&home, &name)?)
        }
        Call::ProjectCreate {
            path,
            new_folder,
            initialize_git,
        } => {
            let home = env.home("HOME is not set, so no new project can be made under it")?;
            to_value(crate::project::create(
                &absolute(&path)?,
                new_folder,
                initialize_git,
                &home,
            )?)
        }
        Call::PathFacts { paths } => to_value(crate::catalog::path_facts(&paths)?),
        Call::RealPaths { paths } => to_value(crate::cleanup::real_paths(&paths)),
        Call::Repository { path } => to_value(crate::cleanup::repository(&absolute(&path)?)),
        Call::JudgeFolders {
            root,
            folders,
            walk,
        } => to_value(crate::cleanup::judge_folders(
            &absolute(&root)?,
            &folders,
            walk,
        )),
        Call::SetAsideFolder { common, folder } => to_value(
            worktrees::set_aside_folder(&absolute(&common)?, &absolute(&folder)?).map_err(
                |error| {
                    HostError::new(
                        ErrorCode::Io,
                        format!("The folder could not be moved aside: {error}"),
                    )
                },
            )?,
        ),
        Call::WorktreeRemoveClean {
            root,
            checkout,
            common,
        } => to_value(crate::cleanup::clean_removal(
            &absolute(&root)?,
            &absolute(&checkout)?,
            &absolute(&common)?,
        )),
        Call::DrainTrash {
            common,
            ours,
            wait_ms,
        } => to_value(crate::cleanup::drain_trash(
            &absolute(&common)?,
            &ours,
            std::time::Duration::from_millis(wait_ms),
        )),
        Call::AccountSignIn { kind, elsewhere } => to_value(crate::account_sign_in::sign_in(
            env,
            &kind,
            elsewhere,
            &mut |report| serde_json::to_value(report).is_ok_and(&mut *progress),
        )?),
        Call::AccountSignInCode { kind, code } => {
            to_value(crate::account_sign_in::take_code(&kind, code))
        }
        Call::AccountSignInDiscard { kind, folder } => {
            to_value(crate::account_sign_in::discard(env, &kind, &folder)?)
        }
        Call::RepositoryClone { source, parent } => {
            let parent = absolute(&parent)?;
            let home = env.home("HOME is not set, so no clone can be made under it")?;
            to_value(crate::clone::clone_reporting(
                &source,
                &parent,
                &home,
                &mut |report| serde_json::to_value(report).map_or(true, &mut *progress),
            ))
        }
        Call::Pane { call } => crate::pane_holders::answer(&env.panes, call),
        Call::PaneWatch => crate::pane_holders::watch(&env.panes, &env.stop, progress),
        Call::GitWatch { common_dirs } => {
            let common_dirs = common_dirs
                .iter()
                .map(|dir| absolute(dir))
                .collect::<HostResult<Vec<_>>>()?;
            to_value(crate::git_watch::watch(
                &common_dirs,
                &env.stop,
                &mut |report| serde_json::to_value(report).is_ok_and(&mut *progress),
            )?)
        }
        Call::SessionWatch { paths } => {
            let files = paths
                .into_iter()
                .map(|named| {
                    let file = session_file(env, &SESSION_FILE_AGENTS, &named)?;
                    Ok(crate::session_watch::Watched { file, named })
                })
                .collect::<HostResult<Vec<_>>>()?;
            to_value(crate::session_watch::watch(
                &files,
                &env.stop,
                &mut |report| serde_json::to_value(report).is_ok_and(&mut *progress),
            )?)
        }
        Call::Git { root, command } => {
            to_value(crate::git_command::run(&absolute(&root)?, &command)?)
        }
        Call::BranchFacts {
            root,
            branch,
            tip,
            base,
        } => to_value(crate::branch_merge::facts(
            &absolute(&root)?,
            &branch,
            tip.as_deref(),
            &base,
        )?),
        Call::BranchMerge {
            root,
            branch,
            tip,
            base,
            message,
        } => to_value(crate::branch_merge::merge(
            &absolute(&root)?,
            &branch,
            tip.as_deref(),
            &base,
            &message,
        )?),
        Call::BranchMergePush {
            root,
            branch,
            tip,
            base,
            message,
        } => to_value(crate::branch_merge::merge_push(
            &absolute(&root)?,
            &branch,
            tip.as_deref(),
            &base,
            &message,
        )?),
        Call::BaseSync { root, base, branch } => to_value(crate::branch_merge::sync_base(
            &absolute(&root)?,
            &base,
            &branch,
        )?),
        Call::BranchDiff {
            root,
            branch,
            base,
            path,
        } => to_value(crate::branch_merge::diff(
            &absolute(&root)?,
            &branch,
            &base,
            &path,
        )?),
        Call::BranchCatchUp { root, head, branch } => to_value(crate::branch_merge::catch_up(
            &absolute(&root)?,
            &head,
            branch.as_deref(),
        )?),
        Call::BranchDiscard { root, branch, tip } => to_value(crate::branch_merge::discard(
            &absolute(&root)?,
            &branch,
            tip.as_deref(),
        )?),
        Call::AiAvailability { backend } => {
            to_value(env.ai.availability(&backend, &|spec| ai_run(env, spec))?)
        }
        Call::AiModels { backend } => to_value(env.ai.models(&backend, &|spec| ai_run(env, spec))?),
        Call::AiExecute { backend, request } => to_value(env.ai.execute(
            &backend,
            &|spec| ai_run(env, spec),
            request,
            &mut || progress(Value::Null),
        )?),
        Call::AiMeasurement { backend } => {
            to_value(env.ai.measurement(&backend, &|spec| ai_run(env, spec))?)
        }
        Call::AiRestart { backend } => {
            to_value(env.ai.restart(&backend, &|spec| ai_run(env, spec))?)
        }
        Call::AiRelease { instance } => {
            env.ai.release(instance);
            to_value(())
        }
        Call::UsagePriceFetch => to_value(crate::usage::fetch_prices()),
        Call::UsageLimitFetch {
            source,
            root,
            profile,
        } => {
            let root = absolute(&root)?;
            let account = profile
                .map(|profile| crate::profiles::usage_account(env, source, &profile))
                .transpose()?;
            to_value(crate::usage::fetch(
                source,
                &root,
                account.as_ref(),
                &mut || progress(Value::Null),
            ))
        }
        Call::ReadAttachments { paths } => to_value(
            crate::attachments::read_sources(&paths, &mut |index| progress(Value::from(index)))
                .map_err(|reason| HostError::new(ErrorCode::InvalidPath, reason))?,
        ),
        Call::ReadDropped { paths } => to_value(
            crate::attachments::read_dropped(&paths, &mut |index| progress(Value::from(index)))
                .map_err(|reason| HostError::new(ErrorCode::InvalidPath, reason))?,
        ),
        Call::RemoveClipboard { path } => to_value(
            crate::attachments::remove_clipboard(Path::new(&path))
                .map_err(|reason| HostError::new(ErrorCode::InvalidPath, reason))?,
        ),
        Call::AgentInstalled { name } => to_value(agent_start_form(Path::new(&name))),
        Call::PromptFile { start, text } => crate::prompt_files::write(env, &start, &text)
            .and_then(|written| serde_json::to_value(written).map_err(|error| error.to_string()))
            .map_err(|reason| HostError::new(ErrorCode::Io, reason)),
        Call::PromptFileRemove { start } => {
            crate::prompt_files::remove(env.state.as_deref(), &start)
                .map(|()| Value::Null)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason))
        }
        Call::AntigravityForkMark {
            account,
            source,
            cwd,
        } => {
            let accounts = antigravity_fork_accounts(env, &account)?;
            let cwd = antigravity_fork_cwd(&cwd)?;
            // A pane agy resumes in a folder it does not trust opens on its
            // trust question, which the screen rules read as idle; `/fork` and Enter
            // would answer it.
            let trusted = accounts
                .resolved()
                .find(|(agent, _)| *agent == hide_session::Agent::Antigravity)
                .and_then(|(_, account)| account.path(hide_agent_adapter::AccountPath::FolderTrust))
                .is_some_and(|settings| hide_ai::antigravity_trusts(settings, &cwd));
            if !trusted {
                return Err(HostError::new(ErrorCode::Io, "antigravity_fork_untrusted"));
            }
            let mark = hide_session::antigravity::fork_mark(&accounts, &source, &cwd)
                .map_err(antigravity_fork_refusal)?;
            to_value(crate::protocol::AntigravityForkMark {
                known: mark.known,
                steps: mark.steps,
            })
        }
        Call::AntigravityFork {
            account,
            source,
            cwd,
            mark,
        } => {
            let accounts = antigravity_fork_accounts(env, &account)?;
            let cwd = antigravity_fork_cwd(&cwd)?;
            let mark = hide_session::antigravity::ForkMark {
                known: mark.known,
                steps: mark.steps,
            };
            to_value(
                hide_session::antigravity::forked(&accounts, &source, &cwd, &mark)
                    .map_err(antigravity_fork_refusal)?,
            )
        }
        Call::AgentTrust {
            agent: kind,
            path,
            trusted,
            profile,
        } => {
            use hide_agent_hooks::account::AccountAt;
            use hide_agent_hooks::folder_trust::{self, Agent, Tools};
            let agent = Agent::of_kind(&kind).ok_or_else(|| {
                HostError::new(ErrorCode::InvalidPath, "agent_trust_agent_unknown")
            })?;
            let home = env.home("agent_trust_home_unavailable")?;
            let home = Path::new(&home);
            let account = match &profile {
                Some(id) => crate::profiles::trust_account(env, &kind, id)?,
                None => None,
            };
            let at = match &account {
                Some(account) => AccountAt::Account { home, account },
                None => AccountAt::Home(home),
            };
            let folder = antigravity_folder(&path).ok_or_else(|| {
                HostError::new(ErrorCode::InvalidPath, "agent_trust_path_invalid")
            })?;
            let folder = folder.as_path();
            let codex = agent.program().and_then(hide_platform::programs::find_cli);
            let tools = Tools {
                codex: codex.as_ref(),
                stop: &env.stop,
            };
            // An automation's own folder is no worktree; any other folder
            // an agent is trusted in is one (docs/agent-hooks.md, Folder
            // trust for the folders Hide starts agents in).
            if trusted {
                let automations = hide_kit::layout::automations_home(home);
                folder_trust::trust_started_folder(agent, at, folder, &automations, tools).map(
                    |added| {
                        // The operator's own answer for the folder, "Do not
                        // trust" included, stays as it is; the start goes on
                        // as it would without Hide.
                        if added == folder_trust::Added::Present {
                            hide_platform::diagnostic!(serde_json::json!({
                                "component": "node",
                                "kind": "agent_trust.operator_decides",
                                "agent": kind,
                            }));
                        }
                    },
                )
            } else {
                folder_trust::forget(agent, home, folder, tools).map(drop)
            }
            .map_err(|failure| HostError::new(ErrorCode::Io, failure.message()))?;
            to_value(())
        }
        Call::ShellIntegration => {
            let executable = std::env::current_exe().ok();
            to_value(
                crate::shell_integration::prepare(env.home.as_deref(), &env.shell, executable.as_deref()).map_err(|error| {
                    HostError::new(
                        ErrorCode::Io,
                        format!("The device's normal shell could not be prepared. Check its shell configuration and reconnect before retrying; no terminal was started. {error}"),
                    )
                })?,
            )
        }
        Call::TerminateGroup { leader } => {
            if leader <= 1 {
                return Err(HostError::new(
                    ErrorCode::InvalidPath,
                    format!("Process group {leader} is not a pane's"),
                ));
            }
            let ended = hide_platform::process::terminate_group(leader).map_err(|error| {
                HostError::new(
                    ErrorCode::Io,
                    format!("ending process group {leader} failed: {error}"),
                )
            })?;
            to_value(match ended {
                hide_platform::process::GroupEnd::Ended { left } => GroupEnd::Ended {
                    left: left
                        .into_iter()
                        .map(|process| LeftRunning {
                            pid: process.pid,
                            reason: process.reason,
                        })
                        .collect(),
                },
                hide_platform::process::GroupEnd::Gone => GroupEnd::Gone,
            })
        }
        Call::ProcessStarts { pids } => to_value(
            pids.into_iter()
                .map(|pid| {
                    let read = hide_platform::process::start_time(pid).and_then(|started| {
                        hide_platform::process::name_of(pid)
                            .map(|name| ProcessStart::Running { started, name })
                    });
                    match read {
                        Ok(running) => running,
                        Err(error) if error.kind() == io::ErrorKind::NotFound => ProcessStart::Gone,
                        Err(error) => ProcessStart::Unreadable {
                            reason: format!("process {pid} could not be read: {error}"),
                        },
                    }
                })
                .collect::<Vec<_>>(),
        ),
        Call::ProcessDescendants { pid } => {
            to_value(hide_platform::process::descendants(pid).map_err(|error| {
                HostError::new(
                    ErrorCode::Io,
                    format!("the processes under {pid} could not be read: {error}"),
                )
            })?)
        }
        Call::LineInput { pid } => {
            use hide_platform::process::LineInput as Read;
            let input = hide_platform::process::line_input(pid).map_err(|error| {
                let code = match error.kind() {
                    io::ErrorKind::NotFound => ErrorCode::NotFound,
                    io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
                    _ => ErrorCode::Io,
                };
                HostError::new(
                    code,
                    format!("the terminal of process {pid} could not be read: {error}"),
                )
            })?;
            to_value(match input {
                Read::Keys => LineInput::Keys,
                Read::Lines { limit } => LineInput::Lines {
                    limit: u32::try_from(limit).unwrap_or(u32::MAX),
                },
                Read::Console => LineInput::Console,
            })
        }
        Call::DiskUsage { paths, shared_git } => {
            let request = crate::disk::DiskRequest {
                paths: paths.iter().map(PathBuf::from).collect(),
                shared_git: shared_git.iter().map(PathBuf::from).collect(),
            };
            to_value(crate::disk::read_with(&request, |row| {
                serde_json::to_value(row).map_or(true, &mut *progress)
            }))
        }
        Call::Gh {
            cwd,
            args,
            repository,
        } => {
            let cwd = cwd.as_deref().map(absolute).transpose()?;
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            to_value(crate::gh::run(cwd.as_deref(), repository.as_deref(), &args))
        }
        Call::Glab { args } => {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            // A line this node does not allow is one a newer core asks for:
            // refused as unsupported, so the core reads "not offered here"
            // and never a failure it would retry.
            if !hide_node_link::glab::allowed(&args) {
                return Err(HostError::new(
                    ErrorCode::Unsupported,
                    "this node does not run that glab command",
                ));
            }
            to_value(crate::glab::run(&args))
        }
        Call::ListeningPorts => to_value(crate::ports::read()),
        Call::MemoryPressure => to_value(crate::memory::pressure()?),
        Call::RunLine {
            line,
            folder,
            timeout_ms,
            subject,
            run,
        } => to_value(crate::run::run(
            &line,
            &absolute(&folder)?,
            timeout_ms,
            &subject,
            &run,
            &env.runs,
        )?),
        Call::RunStop { run } => to_value(env.runs.stop(&run)),
        Call::VolumeFree { path } => to_value(crate::disk::volume_free_bytes(&absolute(&path)?)),
        Call::HookDiagnosis => {
            let home = env.home("HOME is not set, so the agent hooks have no account to read")?;
            let search = hide_platform::programs::account_path_now().ok_or_else(|| {
                HostError::new(
                    ErrorCode::Io,
                    "this account's program search could not be read, so the agents' versions are unknown",
                )
            })?;
            // The records the hooks of this node's daemon wrote: the account's
            // own folder or the one its state folder keeps them in, composed
            // with the installation whose panes this node starts by the rule
            // those panes' hooks apply (the pane id is this node's core's).
            // The answer is the receiving node's own, so it names the state
            // folder it serves and never this process's environment; a folder
            // or a record that does not read is `records_error` on the
            // diagnosis, not a refusal that hides every other row.
            let records = hide_agent_hooks::route::records_of_state(
                &home,
                env.state.as_deref(),
                env.install.id(),
            );
            to_value(hide_agent_hooks::Diagnosis::read_at(
                &home, &search, records,
            ))
        }
        Call::OwedConfirmations { pane } => {
            let home = env.home("HOME is not set, so the agent hooks keep no records")?;
            // The hooks keep their records in the folder of the installation
            // that started their pane, which is this node's own, and that
            // folder is the one this node's daemon reads. It is resolved from
            // the state folder this node serves, never from this process's
            // environment, and the installation is applied once, by the route.
            let records = hide_agent_hooks::route::records_of_state(
                &home,
                env.state.as_deref(),
                env.install.id(),
            )
            .map_err(|error| {
                HostError::new(
                    ErrorCode::Io,
                    format!("the hooks' records folder could not be read: {error}"),
                )
            })?;
            let folder = hide_kit::layout::owed_confirmations_in(&records);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| {
                    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
                });
            to_value(hide_agent_hooks::owed::take(&folder, &pane, now))
        }
        Call::HerdrSave => {
            let home = env.home("HOME is not set, so this account has no Herdr save")?;
            let found = crate::herdr_save::found(&home)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason))?;
            to_value(found)
        }
        Call::GuardrailPolicy { policy, sequence } => {
            // The last sequence written under each home, held across the
            // write so two writes in flight land in order.
            static APPLIED: std::sync::Mutex<std::collections::BTreeMap<PathBuf, u64>> =
                std::sync::Mutex::new(std::collections::BTreeMap::new());
            let home = env.home("guardrail_policy_home_unavailable")?;
            let mut applied = APPLIED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(last) = applied.get(&home).filter(|last| sequence < **last) {
                return Ok(serde_json::json!({ "superseded_by": last }));
            }
            hide_agent_hooks::guardrails::write_policy(&home, &policy)
                .map_err(|error| HostError::new(ErrorCode::Io, error.to_string()))?;
            applied.insert(home, sequence);
            Ok(Value::Null)
        }
        Call::LabelTranscript { request } => {
            let accounts = accounts(env, "label_session_home_unavailable")?;
            label_transcript(&accounts, &request)
        }
        Call::SessionWorkTurn { request } => {
            let accounts = accounts(env, "session_work_home_unavailable")?;
            to_value(
                hide_session::label_transcript::read_work_turn(&accounts, &request)
                    .map_err(|reason| HostError::new(ErrorCode::Io, reason))?,
            )
        }
        Call::SessionActivity { request } => {
            let accounts = accounts(env, "session_activity_home_unavailable")?;
            session_activity(&accounts, &request)
        }
        Call::SessionAccount { request } => {
            let accounts = accounts(env, "session_account_home_unavailable")?;
            let account = hide_session::session_account::read(&accounts, &request)
                .map_err(session_refusal)?;
            to_value(account)
        }
        Call::SessionCarry { request } => {
            let accounts = accounts(env, "session_carry_home_unavailable")?;
            let carried =
                hide_session::session_carry::carry(&accounts, &request).map_err(session_refusal)?;
            to_value(carried)
        }
        Call::SessionThread { request } => {
            let accounts = accounts(env, "session_thread_home_unavailable")?;
            session_thread(&accounts, &request)
        }
        Call::LinkFiles {
            since_unix_ms,
            until_unix_ms,
        } => {
            let accounts = accounts(env, "links_home_unavailable")?;
            let listed = hide_session::links::candidates(&accounts, since_unix_ms, until_unix_ms)
                .map_err(|code| HostError::new(ErrorCode::Io, code))?;
            let mut rows = Vec::with_capacity(listed.files.len() + listed.refused.len());
            for file in listed.files {
                rows.push(to_value(file)?);
            }
            for store in listed.refused {
                rows.push(to_value(store)?);
            }
            Ok(Value::Array(rows))
        }
        Call::UsageFiles {
            agent,
            since_unix_ms,
        } => {
            let accounts = accounts(env, "usage_home_unavailable")?;
            let candidates = hide_session::usage::list(&accounts, agent, since_unix_ms)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason.to_string()))?;
            to_value(candidates)
        }
        Call::UsageRead {
            agent,
            path,
            checkpoint,
        } => {
            let accounts = accounts(env, "usage_home_unavailable")?;
            let path = hide_platform::path::from_wire(&path)
                .map_err(|_| HostError::new(ErrorCode::InvalidPath, "usage_path_invalid"))?;
            let step = hide_session::usage::read(&accounts, agent, &path, checkpoint)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason.to_string()))?;
            to_value(step)
        }
        Call::ProjectSessions { project } => {
            let accounts = accounts(env, "sessions_home_unavailable")?;
            let read = hide_session::SessionCatalog::new(&accounts, project.device_id.clone())
                .project_sessions(&project)
                .map_err(|error| HostError::new(ErrorCode::Io, error.to_string()))?;
            // A store that listed nothing rides the answer as a row of its
            // own, so the core logs why its sessions are absent.
            let mut rows = Vec::with_capacity(read.sessions.len() + read.refusals.len());
            for session in read.sessions {
                rows.push(to_value(session)?);
            }
            for refusal in read.refusals {
                rows.push(to_value(refusal)?);
            }
            Ok(Value::Array(rows))
        }
        Call::SessionStat { path, scope } => session_read(env, &path, scope.as_ref(), |path| {
            crate::sessions::stat(path).map_err(|e| e.to_string())
        }),
        // The core's own node is given its holders when it is made; a
        // device's node starts them in its serve loop, answering the pane
        // socket its panes' `hide` asks on.
        Call::HoldersStart
        | Call::PaneProofAnswer { .. }
        | Call::PaneInspect { .. }
        | Call::StreamWrite { .. }
        | Call::StreamClose { .. } => Err(HostError::new(
            ErrorCode::Unsupported,
            "Only a device node's link carries its panes' credentials and commands",
        )),
        Call::StageAttachment { .. }
        | Call::RemoveAttachments { .. }
        | Call::AttachmentBytes { .. } => Err(HostError::new(
            ErrorCode::Unsupported,
            "A node answered in its core's process stages nothing: its panes take a picked file's own path",
        )),
        Call::BrowserGateway { .. } => Err(crate::browser_gateway::unreached()),
        Call::SessionText { path, scope } => session_read(env, &path, scope.as_ref(), |path| {
            hide_session::read_bounded(path, hide_session::SESSION_READ_LIMIT_BYTES)
                .map_err(|e| e.to_string())
        }),
        Call::SessionConversation {
            agent,
            path,
            scope,
            checkpoint,
        } => {
            let path = session_file(env, &[agent], &path)?;
            let accounts = accounts(env, "sessions_home_unavailable")?;
            let page =
                hide_session::read_session_file(&accounts, agent, &path, Some(&scope), || {
                    hide_session::read_conversation(
                        accounts.home(),
                        agent,
                        &path,
                        &scope,
                        checkpoint,
                    )
                    .map_err(|error| {
                        match hide_session::ReadRefusal::from(error) {
                            motion @ hide_session::ReadRefusal::InMotion(_) => motion,
                            hide_session::ReadRefusal::Refused(_) => {
                                "session_conversation_read_failed".into()
                            }
                        }
                    })
                })
                .map_err(session_refusal)?;
            to_value(page)
        }
        Call::LinkRead { requests } => {
            if requests.len() > hide_session::links::READ_FILE_LIMIT {
                return Err(HostError::new(
                    ErrorCode::InvalidRequest,
                    "links_read_limit",
                ));
            }
            let accounts = accounts(env, "links_home_unavailable")?;
            let mut answers = hide_session::links::read(&accounts, &requests);
            // Agent records carry this node's native cwd. Catalog paths use
            // wire spelling; only the owning node may convert between them.
            for answer in &mut answers {
                if let Some(cwd) = answer.facts.cwd.as_mut() {
                    *cwd = hide_platform::path::to_wire_lossy(Path::new(cwd));
                }
                for mark in &mut answer.facts.named {
                    if let Some(folder) = mark.pr.folder.as_mut() {
                        *folder = hide_platform::path::to_wire_lossy(Path::new(folder));
                    }
                }
            }
            to_value(answers)
        }
        Call::WorktreeRetire {
            root,
            checkout,
            branch,
            discard,
        } => {
            worktrees::retire_owned(&absolute(&root)?, &absolute(&checkout)?, &branch, discard)
                .map_err(|reason| HostError::new(ErrorCode::Io, reason))?;
            to_value(())
        }
        Call::WorktreeRemove { removal } => {
            absolute(&removal.repository_root)?;
            absolute(&removal.checkout_path)?;
            to_value(worktrees::RemovalOutcome::from(
                worktrees::remove_confirmed(&removal),
            ))
        }
        Call::WorktreeRemovalCheck { removal } => {
            absolute(&removal.repository_root)?;
            absolute(&removal.checkout_path)?;
            // A stop is an answer the dialog words, not a refused request.
            to_value(worktrees::check_removal(&removal).err())
        }
        Call::Changes {
            root,
            scope,
            selected,
            committed,
            base,
            diffs,
        } => {
            let root = open_root(&root)?;
            to_value(git::changes(
                &root,
                &git::ChangesQuery {
                    scope,
                    selected,
                    committed,
                    base,
                    diffs,
                },
            )?)
        }
        Call::Create {
            root,
            parent,
            name,
            directory,
        } => {
            let root = open_root(&root)?;
            to_value(mutate::create(
                root.dir(),
                &relative_path(&parent)?,
                &name,
                directory,
            )?)
        }
        Call::Rename { root, path, name } => {
            let root = open_root(&root)?;
            to_value(mutate::rename(root.dir(), &relative_path(&path)?, &name)?)
        }
        Call::Move {
            root,
            path,
            destination,
        } => {
            let root = open_root(&root)?;
            to_value(mutate::move_into(
                root.dir(),
                &relative_path(&path)?,
                &relative_path(&destination)?,
            )?)
        }
        Call::Copy {
            root,
            path,
            destination,
        } => {
            let root = open_root(&root)?;
            to_value(crate::copy::copy_into(
                root.dir(),
                &relative_path(&path)?,
                &relative_path(&destination)?,
            )?)
        }
        Call::Import {
            root,
            destination,
            entries,
        } => {
            let root = open_root(&root)?;
            to_value(crate::copy::import(
                root.dir(),
                &relative_path(&destination)?,
                &entries,
            )?)
        }
        Call::Trash { root, path, inode } => {
            let root = open_root(&root)?;
            to_value(mutate::trash(&root, &relative_path(&path)?, inode)?)
        }
        Call::Save {
            root,
            path,
            contents,
            expected_revision,
        } => {
            let root = open_root(&root)?;
            to_value(save::save(
                root.dir(),
                &relative_path(&path)?,
                contents.as_bytes(),
                &expected_revision,
            )?)
        }
        Call::Feedback { call } => {
            crate::feedback::handle(call, env.state.as_deref()).map_err(|reason| {
                // A full attachments folder is a cap the screen names; any
                // other refusal is the disk's.
                let code = match reason.as_str() {
                    hide_node_link::feedback::PLACE_FULL => ErrorCode::TooLarge,
                    hide_node_link::feedback::SHOT_GONE => ErrorCode::NotFound,
                    _ => ErrorCode::Io,
                };
                HostError::new(code, reason)
            })
        }
        // In a process, a reporting call stops through its reports; there is
        // no request to cancel.
        Call::Cancel { .. } => Ok(Value::Null),
    }
}

/// How the node starts the agent program `name` (`Call::AgentInstalled`),
/// read afresh at each ask: the program its `PATH` search finds, named by
/// its file and npm's launcher read as the program it runs where the shell
/// would find another file by the name (Windows), a batch file Windows runs
/// through `cmd.exe` when that launcher cannot be read, or `None` when
/// nothing is found.
fn agent_start_form(name: &Path) -> Option<crate::protocol::StartForm> {
    use crate::protocol::StartForm;
    use hide_platform::programs::{START_NAMES_FILE, Start};
    hide_ai::resolve_start(name).map(|start| match start {
        Start::Batch => StartForm::Batch,
        Start::Direct { .. } if !START_NAMES_FILE => StartForm::Program,
        Start::Direct { program, leading } => {
            // The wire carries text; a path that is not text cannot be named
            // to the shell, so the start goes by the name as a batch file's.
            let words = std::iter::once(program.into_os_string())
                .chain(leading)
                .map(std::ffi::OsString::into_string)
                .collect::<Result<Vec<_>, _>>();
            match words {
                Ok(mut words) => StartForm::Direct {
                    program: words.remove(0),
                    leading: words,
                },
                Err(_) => {
                    hide_platform::diagnostic!(serde_json::json!({"component": "node", "kind": "agent.start_form_not_text"}));
                    StartForm::Batch
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The end of a link whose input ends by itself, as a test's bytes do.
    fn ends_by_itself() -> LinkEnd {
        LinkEnd::Shut(Box::new(|| {}))
    }

    /// The end of a link over `stream`, as a resident node's.
    #[cfg(unix)]
    fn shuts(stream: &std::os::unix::net::UnixStream) -> LinkEnd {
        let stream = stream.try_clone().unwrap();
        LinkEnd::Shut(Box::new(move || {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }))
    }

    /// A node hands over, once, what its pane's hooks could not confirm,
    /// from the records of the account it runs as, on every system and on
    /// a device alike. The record is written where the route resolves this
    /// node's daemon's records, which is the folder the answer reads, so the
    /// writer and the reader agree on one folder (engineering rule 5).
    #[test]
    fn owed_confirmations_are_handed_over_once_from_the_accounts_hook_records() {
        let home = tempfile::tempdir().unwrap();
        let env = Env::standalone(Some(home.path().to_path_buf()));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let records = hide_agent_hooks::route::records_of_state(home.path(), None, None).unwrap();
        let folder = hide_kit::layout::owed_confirmations_in(&records);
        hide_agent_hooks::owed::owe_in(&folder, "h2:p2", "s1", &["letter-12".to_owned()], now)
            .unwrap();
        let ask = || {
            handle_in(
                Call::OwedConfirmations {
                    pane: "h2:p2".to_owned(),
                },
                &env,
            )
            .unwrap()
        };
        let owed: Option<hide_agent_hooks::owed::Owed> = serde_json::from_value(ask()).unwrap();
        assert_eq!(
            owed,
            Some(hide_agent_hooks::owed::Owed {
                session: "s1".to_owned(),
                ids: vec!["letter-12".to_owned()],
            })
        );
        assert!(ask().is_null(), "handed over once");
    }

    /// A helper answers the hook diagnosis the same way on every system:
    /// one row per hook runtime, read from the account it runs as, with the
    /// version of the program that account's search finds. The core reads it
    /// from each device for the versions its panes run
    /// (`hide_core::kit::DeviceDiagnosisReader`), and nothing in the answer
    /// is the core's own machine's.
    #[test]
    fn a_hook_diagnosis_answers_for_the_account_the_helper_runs_as() {
        let home = tempfile::tempdir().unwrap();
        let env = Env::standalone(Some(home.path().to_path_buf()));
        let answer = handle_in(Call::HookDiagnosis, &env).unwrap();
        let diagnosis: hide_agent_hooks::Diagnosis = serde_json::from_value(answer).unwrap();
        assert_eq!(
            diagnosis
                .runtimes
                .iter()
                .map(|row| row.runtime)
                .collect::<Vec<_>>(),
            hide_agent_hooks::AgentRuntime::ALL
        );
        for row in &diagnosis.runtimes {
            assert!(
                Path::new(&row.path).starts_with(home.path()),
                "{} is read from the account's own home, not {}",
                row.label,
                row.path
            );
        }
    }

    #[test]
    fn activity_helper_answers_metadata_only_and_refuses_unsupported_references() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(".codex/sessions/2026/01/01");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("activity.jsonl");
        let contents =
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"native-a\"}}\nsecret conversation\n";
        std::fs::write(&path, contents).unwrap();
        let mut request = hide_session::session_activity::SessionActivityRequest {
            account: Default::default(),
            agent: hide_session::Agent::Codex,
            reference_kind: "path".to_owned(),
            reference_value: path.to_string_lossy().into_owned(),
            cwd: None,
            exact_route: false,
            expected_id: None,
        };
        let answer = session_activity(&hide_session::Accounts::new(home.path()), &request).unwrap();
        assert_eq!(answer.as_object().unwrap().len(), 3);
        assert_eq!(answer["bytes"], contents.len() as u64);
        assert_eq!(answer["write_mark"], contents.len() as u64);
        assert!(answer["modified_at_unix_ms"].as_u64().unwrap() > 0);
        let serialized = answer.to_string();
        assert!(!serialized.contains("native-a"));
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains(&request.reference_value));
        let call = Call::SessionActivity {
            request: request.clone(),
        };
        assert_eq!(
            serde_json::from_value::<Call>(serde_json::to_value(&call).unwrap()).unwrap(),
            call
        );
        request.reference_kind = "opaque".to_owned();
        let error =
            session_activity(&hide_session::Accounts::new(home.path()), &request).unwrap_err();
        assert_eq!(error.code, ErrorCode::Unsupported);
        assert_eq!(error.message, "session_kind_unsupported");
    }

    /// A database of a form no read knows is a record Hide does not support,
    /// which the window says in those words; one it could not open is a read
    /// that failed, and one its agent is writing is asked again.
    #[test]
    fn a_database_of_an_unknown_form_is_an_unsupported_record() {
        for (reason, code) in [
            ("hermes_db_schema_unknown", ErrorCode::Unsupported),
            ("opencode_db_schema_unknown", ErrorCode::Unsupported),
            ("opencode_db_version_1", ErrorCode::Unsupported),
            ("opencode_db_unreadable", ErrorCode::Io),
        ] {
            let error = session_refusal(hide_session::ReadRefusal::from(reason));
            assert_eq!((error.code, error.message.as_str()), (code, reason));
        }
        let writing = hide_session::ReadRefusal::InMotion("opencode_db_busy");
        assert_eq!(session_refusal(writing).code, ErrorCode::Busy);
    }

    /// A session read names a file the core found in the agents' session
    /// folders; a path outside them, or a link planted inside one that
    /// leads out, is refused unread, and a pipe in their place is refused
    /// at once instead of holding the node.
    #[cfg(unix)]
    #[test]
    fn a_session_read_stays_in_the_session_folders_and_never_waits() {
        let home = tempfile::tempdir().unwrap();
        let env = Env::standalone(Some(home.path().to_path_buf()));
        let folder = home.path().join(".claude/projects/-project");
        std::fs::create_dir_all(&folder).unwrap();
        let session = folder.join("session.jsonl");
        std::fs::write(&session, "{\"type\":\"user\"}\n").unwrap();
        let secret = home.path().join("secret.jsonl");
        std::fs::write(&secret, "secret\n").unwrap();
        let planted = folder.join("planted.jsonl");
        std::os::unix::fs::symlink(&secret, &planted).unwrap();
        let named = |path: &Path| path.to_string_lossy().into_owned();
        let reads = |path: String| {
            vec![
                Call::SessionText {
                    path: path.clone(),
                    scope: None,
                },
                Call::SessionStat {
                    path: path.clone(),
                    scope: None,
                },
                Call::SessionConversation {
                    agent: hide_session::Agent::Claude,
                    path: path.clone(),
                    scope: hide_session::SessionReadScope {
                        id: "session".into(),
                        cwd: "/".into(),
                    },
                    checkpoint: None,
                },
            ]
        };

        for call in reads(named(&session)) {
            handle_in(call, &env).unwrap();
        }
        for (path, code) in [
            (named(&secret), ErrorCode::OutsideRoot),
            (named(&planted), ErrorCode::OutsideRoot),
            ("session.jsonl".to_owned(), ErrorCode::InvalidPath),
        ] {
            for call in reads(path.clone()) {
                let refused = handle_in(call, &env).unwrap_err();
                assert_eq!(refused.code, code, "{path}");
            }
        }
        let pipe = folder.join("pipe.jsonl");
        let made = std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap();
        assert!(made.success());
        let (sender, answers) = mpsc::channel();
        std::thread::spawn(move || {
            for call in reads(named(&pipe)) {
                if matches!(call, Call::SessionStat { .. }) {
                    continue;
                }
                sender.send(handle_in(call, &env).map(|_| ())).unwrap();
            }
        });
        for _ in 0..2 {
            let refused = answers
                .recv_timeout(Duration::from_secs(5))
                .expect("a pipe read answers at once");
            assert_eq!(refused.unwrap_err().code, ErrorCode::Io);
        }
    }

    #[test]
    fn queued_native_archive_and_memory_reads_refuse_a_replaced_catalog_owner() {
        for agent in [hide_session::Agent::Pi, hide_session::Agent::Omp] {
            queued_native_catalog_owner(agent);
        }
    }

    fn queued_native_catalog_owner(agent: hide_session::Agent) {
        let home = tempfile::tempdir().unwrap();
        let cwd = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let (root, bucket) = match agent {
            hide_session::Agent::Pi => (
                ".pi/agent/sessions",
                format!(
                    "--{}--",
                    cwd.to_string_lossy()
                        .trim_start_matches(['/', '\\'])
                        .replace(['/', '\\', ':'], "-")
                ),
            ),
            hide_session::Agent::Omp => {
                let temporary =
                    hide_platform::fs::identity::canonical(std::env::temp_dir()).unwrap();
                let relative = cwd.strip_prefix(temporary).unwrap();
                (
                    ".omp/agent/sessions",
                    format!(
                        "-tmp-{}",
                        relative.to_string_lossy().replace(['/', '\\', ':'], "-")
                    ),
                )
            }
            _ => unreachable!("native-file fixture"),
        };
        let folder = home.path().join(root).join(bucket);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("native.jsonl");
        let env = Env::standalone(Some(home.path().to_path_buf()));
        let scope = hide_session::SessionReadScope {
            id: "owner-a".into(),
            cwd: cwd.display().to_string(),
        };
        let reads = || {
            vec![
                Call::SessionText {
                    path: path.display().to_string(),
                    scope: Some(scope.clone()),
                },
                Call::SessionStat {
                    path: path.display().to_string(),
                    scope: Some(scope.clone()),
                },
                Call::SessionConversation {
                    agent,
                    path: path.display().to_string(),
                    scope: scope.clone(),
                    checkpoint: None,
                },
            ]
        };
        let write = |id| {
            std::fs::write(&path, format!("{}\n{}\n",
            serde_json::json!({"type":"session", "version":3, "id":id, "cwd":cwd}),
            serde_json::json!({"type":"message", "message":{"role":"user", "content":[{"type":"text", "text":"private native history"}]}}))).unwrap()
        };
        write("owner-a");
        for call in reads() {
            handle_in(call, &env).unwrap();
        }
        write("owner-b");
        for call in reads() {
            let error = handle_in(call, &env).unwrap_err();
            assert_eq!(error.code, ErrorCode::Io);
            assert_eq!(error.message, "label_session_id_mismatch");
        }
    }

    /// The SSH channel is gone: nothing written reaches anyone.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn a_closed_channel_ends_the_helper_with_requests_still_arriving() {
        // More requests than workers: the first failed answer ends the link,
        // and the requests still arriving must not keep the helper running.
        let requests: String = (1..=CONCURRENCY as u64 * 3)
            .map(|id| format!("{{\"id\":{id},\"op\":\"hello\"}}\n"))
            .collect();
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(serve(
                io::Cursor::new(requests.into_bytes()),
                Closed,
                ends_by_itself(),
            ));
        });
        let result = finished
            .recv_timeout(Duration::from_secs(10))
            .expect("the helper kept running after its channel closed");
        // Whichever ends the link first: the input's end, or the failed
        // answer, which is the link's failure.
        assert!(
            result
                .as_ref()
                .map_or_else(|error| error.kind() == io::ErrorKind::BrokenPipe, |()| true),
            "{result:?}"
        );
    }

    /// What the helper writes, kept for the test to read.
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);

    impl Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Every background worker held by a Git watch, which reports until
    /// stopped: the reader still queues, answers past its queue busy, reads
    /// each cancel, and ends at the end of its input.
    #[cfg(unix)]
    #[test]
    fn the_reader_never_waits_for_a_worker() {
        use std::os::unix::net::UnixStream;
        /// Each line the helper writes, as it writes it.
        struct Lines(mpsc::Sender<Vec<u8>>);
        impl Write for Lines {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let _ = self.0.send(bytes.to_vec());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let common = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(common.path().join("refs/heads")).unwrap();
        let line = |id: u64, call: Call| {
            let mut line = serde_json::to_vec(&Request { id, call }).unwrap();
            line.push(b'\n');
            line
        };
        let watch = || Call::GitWatch {
            common_dirs: vec![common.path().to_string_lossy().into_owned()],
        };
        let (mut input, theirs) = UnixStream::pair().unwrap();
        let (written, lines) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(serve_in(
                io::BufReader::new(theirs.try_clone().unwrap()),
                Lines(written),
                Env::of_process(),
                Services::none(shuts(&theirs)),
            ));
        });
        let mut text = String::new();
        let mut next = || {
            let bytes = lines
                .recv_timeout(Duration::from_secs(20))
                .expect("the helper went quiet");
            text.push_str(std::str::from_utf8(&bytes).unwrap());
            text.clone()
        };
        for id in 1..=BACKGROUND_CONCURRENCY as u64 {
            input.write_all(&line(id, watch())).unwrap();
        }
        // Every background worker holds a watch once each has reported.
        let mut reported = std::collections::BTreeSet::new();
        while reported.len() < BACKGROUND_CONCURRENCY {
            for progress in next()
                .lines()
                .filter_map(|line| serde_json::from_str::<Progress>(line).ok())
            {
                reported.insert(progress.progress);
            }
        }
        // A fetch is background work too, so it queues behind the watches;
        // the folder is no repository, so each answers at once once it runs.
        let fetch = || Call::FetchRemote {
            path: common.path().to_string_lossy().into_owned(),
        };
        for id in 0..=QUEUED as u64 {
            input.write_all(&line(100 + id, fetch())).unwrap();
        }
        for request in 1..=BACKGROUND_CONCURRENCY as u64 {
            input
                .write_all(&line(200 + request, Call::Cancel { request }))
                .unwrap();
        }
        input.shutdown(std::net::Shutdown::Write).unwrap();
        let result = finished
            .recv_timeout(Duration::from_secs(20))
            .expect("the helper waited behind its workers");
        assert!(result.is_ok(), "{result:?}");
        let mut text = String::new();
        while let Ok(bytes) = lines.try_recv() {
            text.push_str(std::str::from_utf8(&bytes).unwrap());
        }
        let answers: Vec<(u64, Option<ErrorCode>)> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<Response>(line).ok())
            .map(|answer| match answer.outcome {
                Outcome::Error(error) => (answer.id, Some(error.code)),
                _ => (answer.id, None),
            })
            .collect();
        let busy = 100 + QUEUED as u64;
        assert!(
            answers.contains(&(busy, Some(ErrorCode::Busy))),
            "{answers:?}"
        );
        for id in (1..=BACKGROUND_CONCURRENCY as u64)
            .chain(100..busy)
            .chain(201..=200 + BACKGROUND_CONCURRENCY as u64)
        {
            assert!(
                answers
                    .iter()
                    .any(|(answered, code)| *answered == id && *code != Some(ErrorCode::Busy)),
                "request {id} was not answered: {answers:?}"
            );
        }
    }

    /// Every background worker held by a Git watch, which reports until
    /// stopped: link control (a greeting) and a machine call are still
    /// answered at once, each from its own lane.
    #[cfg(unix)]
    #[test]
    fn link_control_and_machine_calls_are_answered_while_every_background_worker_is_held() {
        use std::os::unix::net::UnixStream;
        struct Lines(mpsc::Sender<Vec<u8>>);
        impl Write for Lines {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let _ = self.0.send(bytes.to_vec());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let common = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(common.path().join("refs/heads")).unwrap();
        let line = |id: u64, call: Call| {
            let mut line = serde_json::to_vec(&Request { id, call }).unwrap();
            line.push(b'\n');
            line
        };
        let (mut input, theirs) = UnixStream::pair().unwrap();
        let (written, lines) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = serve_in(
                io::BufReader::new(theirs.try_clone().unwrap()),
                Lines(written),
                Env::of_process(),
                Services::none(shuts(&theirs)),
            );
        });
        for id in 1..=BACKGROUND_CONCURRENCY as u64 {
            let watch = Call::GitWatch {
                common_dirs: vec![common.path().to_string_lossy().into_owned()],
            };
            input.write_all(&line(id, watch)).unwrap();
        }
        let mut reported = std::collections::BTreeSet::new();
        while reported.len() < BACKGROUND_CONCURRENCY {
            let bytes = lines
                .recv_timeout(Duration::from_secs(20))
                .expect("the helper went quiet");
            for progress in std::str::from_utf8(&bytes)
                .unwrap()
                .lines()
                .filter_map(|line| serde_json::from_str::<Progress>(line).ok())
            {
                reported.insert(progress.progress);
            }
        }
        input.write_all(&line(100, Call::Hello)).unwrap();
        input
            .write_all(&line(101, Call::RealPaths { paths: Vec::new() }))
            .unwrap();
        let mut answered = std::collections::BTreeMap::new();
        while answered.len() < 2 {
            let bytes = lines
                .recv_timeout(Duration::from_secs(5))
                .expect("a call waited behind the Git watches");
            for answer in std::str::from_utf8(&bytes)
                .unwrap()
                .lines()
                .filter_map(|line| serde_json::from_str::<Response>(line).ok())
            {
                answered.insert(answer.id, matches!(answer.outcome, Outcome::Ok(_)));
            }
        }
        assert_eq!(answered, [(100, true), (101, true)].into());
        for request in 1..=BACKGROUND_CONCURRENCY as u64 {
            input
                .write_all(&line(200 + request, Call::Cancel { request }))
                .unwrap();
        }
    }

    /// A link's end stops its own calls and no other link's: a node serves
    /// one link after another (a node that dials its core again), and a
    /// watch on the next link still reports a change after the first link
    /// ended, until its own input ends.
    #[cfg(unix)]
    #[test]
    fn a_link_s_end_stops_its_own_calls_and_not_the_next_link_s() {
        use hide_node_link::worktrees::GitWatchReport;
        use std::os::unix::net::UnixStream;
        struct Lines(mpsc::Sender<Vec<u8>>);
        impl Write for Lines {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let _ = self.0.send(bytes.to_vec());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        serve_in(
            io::BufReader::new(&b""[..]),
            Vec::new(),
            Env::of_process(),
            Services::none(ends_by_itself()),
        )
        .unwrap();

        let common = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(common.path().join("refs/heads")).unwrap();
        let mut line = serde_json::to_vec(&Request {
            id: 1,
            call: Call::GitWatch {
                common_dirs: vec![common.path().to_string_lossy().into_owned()],
            },
        })
        .unwrap();
        line.push(b'\n');
        let (mut input, theirs) = UnixStream::pair().unwrap();
        let (written, lines) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(serve_in(
                io::BufReader::new(theirs.try_clone().unwrap()),
                Lines(written),
                Env::of_process(),
                Services::none(shuts(&theirs)),
            ));
        });
        input.write_all(&line).unwrap();
        let mut text = String::new();
        let mut reports = |until: &dyn Fn(&GitWatchReport) -> bool| loop {
            let bytes = lines
                .recv_timeout(Duration::from_secs(20))
                .expect("the watch went quiet");
            text.push_str(std::str::from_utf8(&bytes).unwrap());
            while let Some(end) = text.find('\n') {
                let written: String = text.drain(..=end).collect();
                assert!(
                    serde_json::from_str::<Response>(&written).is_err(),
                    "the watch ended while its link was open: {written}"
                );
                if let Ok(progress) = serde_json::from_str::<Progress>(&written)
                    && until(&serde_json::from_value(progress.report).unwrap())
                {
                    return;
                }
            }
        };
        reports(&|report| matches!(report, GitWatchReport::Watching { .. }));
        std::fs::write(common.path().join("refs/heads/main"), b"0000").unwrap();
        reports(&|report| !matches!(report, GitWatchReport::Watching { .. }));

        input.shutdown(std::net::Shutdown::Write).unwrap();
        let result = finished
            .recv_timeout(Duration::from_secs(20))
            .expect("the watch outlived its link");
        assert!(result.is_ok(), "{result:?}");
    }

    use hide_node_link::holders::{
        HolderError, HolderProcess, HolderProcesses, HolderProof, HolderRecovery, HolderScroll,
        PaneEnded, PaneFactsSink, PaneHolders, PaneInput, ScreenRules, StyledRead,
    };

    /// Holders whose ownership is the state folder's real pane lock, taken
    /// as a node's holders take it, and asked nothing else.
    enum LockHolders {
        Unowned(hide_kit::panes::Panes),
        Owned(#[allow(dead_code)] hide_kit::panes::Owner),
    }
    impl PaneHolders for LockHolders {
        fn own(self: Arc<Self>, within: Duration) -> Result<Arc<dyn PaneHolders>, HolderError> {
            let LockHolders::Unowned(panes) = &*self else {
                unreachable!()
            };
            let owner = panes
                .acquire(within)
                .map_err(|message| HolderError::Unreachable { message })?;
            Ok(Arc::new(LockHolders::Owned(owner)))
        }
        fn recovered(&self, _: Duration) -> Result<HolderRecovery, HolderError> {
            Ok(HolderRecovery::default())
        }
        fn terminate(&self, _: &str) -> Result<Option<u64>, HolderError> {
            unreachable!()
        }
        fn read(&self, _: &str, _: u16) -> Result<(String, bool), HolderError> {
            unreachable!()
        }
        fn read_with_screen(
            &self,
            pane: &str,
            lines: u16,
            _: std::time::Duration,
        ) -> Result<hide_node_link::holders::PaneRead, HolderError> {
            let (text, truncated) = self.read(pane, lines)?;
            Ok(hide_node_link::holders::PaneRead {
                body: hide_node_link::holders::PaneText { text, truncated },
                screen: None,
            })
        }
        fn read_styled(&self, _: &str, _: StyledRead) -> Result<(String, bool), HolderError> {
            unreachable!()
        }
        fn read_visible(&self, _: &str) -> Result<String, HolderError> {
            unreachable!()
        }
        fn scroll(&self, _: &str, _: Option<u64>) -> Result<HolderScroll, HolderError> {
            unreachable!()
        }
        fn processes(&self, _: &str, _: Duration) -> Result<HolderProcesses, HolderError> {
            unreachable!()
        }
        fn process(
            &self,
            _: &str,
            _: u32,
            _: Duration,
        ) -> Result<Option<HolderProcess>, HolderError> {
            unreachable!()
        }
        fn proof(&self, _: &str) -> Result<HolderProof, HolderError> {
            unreachable!()
        }
        fn input(&self, _: &str, _: PaneInput) -> Result<(), HolderError> {
            unreachable!()
        }
        fn letter(
            &self,
            _: &str,
            _: Vec<PaneInput>,
            _: PaneInput,
            _: Duration,
        ) -> Result<(), HolderError> {
            unreachable!()
        }
        fn watch_ends(&self, _: PaneEnded) {}
        fn watch_facts(&self, _: PaneFactsSink) {}
        fn set_rules(&self, _: &str, _: Option<ScreenRules>) -> Result<(), HolderError> {
            unreachable!()
        }
    }

    /// A node serving a link whose output is `output`, asked by its core for
    /// its panes (`Recovered`, answered as id 1); the test's end of the
    /// link, the node's result once its loop returns, and whether its state
    /// folder's pane lock is free.
    struct OwningNode {
        core: hide_platform::ipc::LocalStream,
        finished: mpsc::Receiver<io::Result<()>>,
        home: tempfile::TempDir,
    }

    impl OwningNode {
        fn start(output: impl Write + Send + 'static) -> Self {
            use hide_node_link::holders::PaneCall;
            let home = tempfile::tempdir().unwrap();
            let env = Env {
                panes: crate::pane_holders::PaneSlot::holding(Arc::new(LockHolders::Unowned(
                    Self::panes(home.path()),
                ))),
                ..Env::of_process()
            };
            let (mut core, theirs) = hide_platform::ipc::LocalStream::pair().unwrap();
            let (done, finished) = mpsc::channel();
            let ending = theirs.shutdown_handle();
            std::thread::spawn(move || {
                let _ = done.send(serve_in(
                    io::BufReader::new(theirs),
                    output,
                    env,
                    Services::none(LinkEnd::Shut(Box::new(move || ending.shutdown()))),
                ));
            });
            let mut recover = serde_json::to_vec(&Request {
                id: 1,
                call: Call::Pane {
                    call: PaneCall::Recovered { timeout_ms: 5_000 },
                },
            })
            .unwrap();
            recover.push(b'\n');
            core.write_all(&recover).unwrap();
            Self {
                core,
                finished,
                home,
            }
        }

        fn panes(home: &Path) -> hide_kit::panes::Panes {
            hide_kit::panes::Panes::open(home, &home.join("state"), |_| {}).unwrap()
        }

        fn lock_is_free(&self) -> bool {
            Self::panes(self.home.path())
                .acquire(Duration::ZERO)
                .is_ok()
        }
    }

    /// The lines a node wrote until it answered its core's id 1, refusing
    /// nothing.
    fn answered_for_its_panes(written: &mpsc::Receiver<Vec<u8>>) {
        let mut said = Vec::new();
        while !String::from_utf8_lossy(&said).contains("\"id\":1") {
            said.extend(
                written
                    .recv_timeout(Duration::from_secs(20))
                    .expect("the node never answered for its panes"),
            );
        }
        assert!(
            !String::from_utf8_lossy(&said).contains("\"error\""),
            "the node refused the ownership: {}",
            String::from_utf8_lossy(&said)
        );
    }

    /// A node whose core went silent with its connection still open, as a
    /// server's end stays after the other machine roamed off its network
    /// (with-hide/hide#2882), ends its link within the silence limit and
    /// lets go of its state folder's pane ownership, so the node of the
    /// core's next link takes it; its output stuck in a write meanwhile, as
    /// one is once the connection's buffers are full, holds none of it up.
    #[test]
    fn a_node_whose_core_falls_silent_ends_its_link_and_lets_its_panes_go() {
        use hide_node_link::liveness::{HEARTBEAT, HEARTBEAT_LIMIT, PING_LINE};

        /// The core's end of the output: it takes the node's lines until
        /// the answer for its panes, then holds the next write, telling the
        /// test what it holds, until the test lets it go.
        struct Stalls {
            written: mpsc::Sender<Vec<u8>>,
            answered: bool,
            held: mpsc::Sender<Vec<u8>>,
            release: mpsc::Receiver<()>,
        }
        impl Write for Stalls {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.answered {
                    let _ = self.held.send(bytes.to_vec());
                    let _ = self.release.recv();
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                self.answered = String::from_utf8_lossy(bytes).contains("\"id\":1");
                let _ = self.written.send(bytes.to_vec());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (written, lines) = mpsc::channel();
        let (held, holding) = mpsc::channel();
        let (let_go, release) = mpsc::channel();
        let node = OwningNode::start(Stalls {
            written,
            answered: false,
            held,
            release,
        });
        answered_for_its_panes(&lines);
        assert!(
            !node.lock_is_free(),
            "the node does not hold the ownership it answered for"
        );
        let stuck = holding
            .recv_timeout(HEARTBEAT + Duration::from_secs(5))
            .expect("the node never wrote again after its answer");
        assert_eq!(stuck, PING_LINE, "the node's next line was not its ping");

        // The core sends nothing more and never closes its end, and the
        // node's write stays stuck.
        let ended = node
            .finished
            .recv_timeout(HEARTBEAT_LIMIT + Duration::from_secs(15))
            .expect("the node kept a link whose core sent nothing");
        let error = ended.expect_err("a silent core is not an ended input");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert!(
            node.lock_is_free(),
            "the node's pane ownership outlived its silent link"
        );
        drop(let_go);
    }

    /// A node whose output failed ends its link and lets go of its pane
    /// ownership even while its core keeps writing: the core's pings keep
    /// the input alive, and only the failed write says the link is gone.
    #[test]
    fn a_node_whose_output_fails_ends_its_link_while_its_core_still_pings() {
        /// The core's end of the output: it takes the node's lines until the
        /// answer for its panes and fails every write after it.
        struct Fails {
            written: mpsc::Sender<Vec<u8>>,
            answered: bool,
        }
        impl Write for Fails {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.answered {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                self.answered = String::from_utf8_lossy(bytes).contains("\"id\":1");
                let _ = self.written.send(bytes.to_vec());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (written, lines) = mpsc::channel();
        let mut node = OwningNode::start(Fails {
            written,
            answered: false,
        });
        answered_for_its_panes(&lines);
        assert!(
            !node.lock_is_free(),
            "the node does not hold the ownership it answered for"
        );
        let mut pinging = node.core.duplicate();
        let (stop, stopped) = mpsc::channel::<()>();
        let pinger = std::thread::spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(Duration::from_millis(200))
            {
                if pinging.write_all(PING_LINE).is_err() {
                    return;
                }
            }
        });
        // An answer the node cannot write.
        let mut hello = serde_json::to_vec(&Request {
            id: 2,
            call: Call::Hello,
        })
        .unwrap();
        hello.push(b'\n');
        node.core.write_all(&hello).unwrap();

        let ended = node
            .finished
            .recv_timeout(Duration::from_secs(10))
            .expect("the node kept a link whose output failed");
        let error = ended.expect_err("a failed output is not an ended input");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe, "{error}");
        assert!(
            node.lock_is_free(),
            "the node's pane ownership outlived its failed link"
        );
        drop(stop);
        pinger.join().unwrap();
    }

    /// A request whose id is still running is refused, and the running one
    /// keeps its own cancel.
    #[cfg(unix)]
    #[test]
    fn a_repeated_id_is_refused_and_leaves_the_running_call_alone() {
        use std::os::unix::net::UnixStream;
        let common = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(common.path().join("refs/heads")).unwrap();
        let line = |id: u64, call: Call| {
            let mut line = serde_json::to_vec(&Request { id, call }).unwrap();
            line.push(b'\n');
            line
        };
        let watch = || Call::GitWatch {
            common_dirs: vec![common.path().to_string_lossy().into_owned()],
        };
        let (mut input, theirs) = UnixStream::pair().unwrap();
        let kept = Kept::default();
        let output = kept.clone();
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(serve_in(
                io::BufReader::new(theirs.try_clone().unwrap()),
                output,
                Env::of_process(),
                Services::none(shuts(&theirs)),
            ));
        });
        input.write_all(&line(7, watch())).unwrap();
        input.write_all(&line(7, watch())).unwrap();
        input
            .write_all(&line(8, Call::Cancel { request: 7 }))
            .unwrap();
        input.shutdown(std::net::Shutdown::Write).unwrap();
        let result = finished
            .recv_timeout(Duration::from_secs(20))
            .expect("the cancelled watch kept the helper running");
        assert!(result.is_ok(), "{result:?}");
        let written = String::from_utf8(kept.0.lock().unwrap().clone()).unwrap();
        let mut answers: Vec<(u64, Option<ErrorCode>)> = written
            .lines()
            .filter_map(|line| serde_json::from_str::<Response>(line).ok())
            .map(|answer| match answer.outcome {
                Outcome::Error(error) => (answer.id, Some(error.code)),
                _ => (answer.id, None),
            })
            .collect();
        answers.sort_by_key(|(id, code)| (*id, code.is_none()));
        assert_eq!(
            answers,
            [(7, Some(ErrorCode::InvalidRequest)), (7, None), (8, None)]
        );
    }

    /// A device refuses, unrun, what acts with the operator's logins, and
    /// still answers its own work on the same channel.
    #[test]
    fn a_device_refuses_the_core_machine_s_requests_unrun() {
        let requests = [
            r#"{"id":1,"op":"gh","cwd":null,"args":["auth","status"]}"#,
            r#"{"id":2,"op":"usage_limit_fetch","source":"claude_usage","root":"/"}"#,
            r#"{"id":3,"op":"usage_limit_fetch","source":"codex_usage","root":"/"}"#,
            r#"{"id":4,"op":"hello"}"#,
        ];
        let input = requests.join("\n") + "\n";
        let kept = Kept::default();
        serve(
            io::Cursor::new(input.into_bytes()),
            kept.clone(),
            ends_by_itself(),
        )
        .unwrap();
        let written = String::from_utf8(kept.0.lock().unwrap().clone()).unwrap();
        let mut answers: Vec<Response> = written
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        answers.sort_by_key(|answer| answer.id);
        assert_eq!(answers.len(), 4, "{written}");
        for answer in &answers[..3] {
            match &answer.outcome {
                Outcome::Error(error) => assert_eq!(error.code, ErrorCode::Unsupported),
                other => panic!("request {} was answered: {other:?}", answer.id),
            }
        }
        assert!(matches!(answers[3].outcome, Outcome::Ok(_)));
    }
}
