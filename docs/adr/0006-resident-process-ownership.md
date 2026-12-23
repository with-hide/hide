# 0006. Resident process ownership

- Status: Accepted
- Date: 2026-10-04
- Code: `desktop/src/main/spawn.ts`, `desktop/src/main/host.ts`, `hided/src/supervisor.rs`, `hide-core/src/recover.rs`, `hide-node/src/terminal/holder.rs`, `hide-node/src/ssh/host.rs`, `hide-node/src/runtime.rs`, `hide-host/src/serve.rs`

## Decision

### Resident process ownership

The process that starts a resource and the lifetime owner are not always the same: the desktop host deliberately starts session services that outlive its window.
That product lifetime is the local exception to treating host quit as the end of every child; it does not exempt the service's own workers from engineering principle #14's cleanup rule or #15's caps.
The following table describes Hide's current macOS startup path, not an operator's separate service configuration or a promise of restored live processes.

| Process | Starter and lifetime owner | Stop condition | App quit | Reboot and login |
| --- | --- | --- | --- | --- |
| Desktop host computer-use reader | The Electron main host owns `ComputerUse` and its one timer and four powerMonitor subscriptions. | Host quit clears the timer and removes every subscription. A closed shell connection releases its activity and Needs You demand in hided. | Ends with the host; hided continues with no activity from that host. | Gone; the next host starts a fresh reader and replays its current value when its shell connects. |
| hided | `hide connect` serializes discovery in its state folder, returns a matching healthy daemon or starts the sibling `hided`; the daemon owns the core and its background work. | `hide stop`, a stop signal or idle expiry; default idle expiry is 600 s with no clients and no pane of this machine's holders that may still run, unless daemon keep-alive or paired-phone Mobile keep-alive holds it. A bundled connect also replaces a healthy daemon of another build in that same state folder, except a core its login item runs, which it updates or refuses (Updating the core); an unbundled CLI refuses it. | Continues; no-window screen readers pause, while label work and the daemon's own lifetime policy remain active. | The old process is gone; `hide connect` starts another on demand. Discovery installs no login item; a paired machine's core runs under one ([A paired machine's core stays on](0008-updating-the-core.md#a-paired-machines-core-stays-on)), which starts it again at login and after any exit while its marker exists. |
| Device node (`hided node serve`) | The core starts one `ssh <alias>` for a consented device, whose start script execs the node; the node serves that child's stdin/stdout and, for the link's life only, its panes' bootstrap socket (`hide-host/src/panes.rs`). | EOF, unusable request framing, output failure or 30 s without a byte from its core (`HEARTBEAT_LIMIT`; the core pings every 10 s) ends admission and closes the pane socket, its streams and its folder; scoped workers finish before node exit. Core close/revoke ends the `ssh` child, which ends the node; consent revocation drains admitted work up to its bound. | A helper may continue while the surviving daemon retains its connection; window closure alone is not helper shutdown. | The process/channel is gone. A later consented connection starts another helper; this helper path installs no login service. |
| Node-role hided (M) | `hide connect` on a machine whose state folder has a placement record starts the sibling `hided`, which runs the node role; it owns its one SSH connection to C, the attach channel, the relays, the local forward and the watch thread, all ended with it. | `hide stop`, a stop signal, or idle: no screen open and no holder pane that may still run, by the same rule as the core role (`server::watch_idle`). | Continues; the host does not signal it. | Gone; the next `hide connect` starts it. Nothing is installed to start it. |
| Desk process (the chosen agent's ACP adapter) | The core's Desk worker (`hide-core/src/runtime/desk/worker.rs`) starts it tied to hided (`OwnedChild::spawn_tied`) on the operator's first message while Desk is switched on, and is its one owner; see [Desk](0032-desk.md#desk). | `새 대화`, `다시 시작`, Desk switched off, a switch to another agent, the stream's end, the tree crossing 48 processes or 4 GiB after a turn, or the worker's end; each ends the whole tree and revokes its capability. | Continues with hided; ends with it, however hided ends. | Gone; the next message starts another and loads the last session. Nothing is installed to start it. |
| A read of an agent's commands (the agent's ACP process, started only to read its `/` list) | The thread of the core's Desk worker that reads the lists (`hide-core/src/runtime/desk/lists.rs`, `hide_desk::read_ahead`) starts it tied to hided, one at a time, while Desk is switched on, for an agent in place and switched on in Settings › Agents whose list's mark moved, at a look, an install or a `/`; see [Desk's commands](0032-desk.md#desks-commands). | Its list arriving (and a second for a longer one), its refusal, 10 s without a list after its session opened, 60 s from its start, Desk switched off or the worker's end; each ends the whole tree after deleting the session where the agent offers it. It is never prompted and gets no capability, and the thread keeps no timer. | Ends with hided, however hided ends. | Gone; the next look reads the lists whose mark moved. |
| Attach role (`hided attach`, C) | C's sshd starts it on the exec channel M opens; it starts no core and pipes the channel to C's running core. | Its channel ends, C's core socket closes, or 30 s pass without a byte from M. | Not the app's. | Gone with sshd; M dials again. |

The local executable authorities are `desktop/src/main/{host,spawn}.ts`, `hided/src/{cli,env,lib,server}.rs`, `hide-node/src/ssh/host.rs` and `hide-host/src/serve.rs` with `hided/src/node_cli.rs`.
Which of these a `hided` process is comes from its arguments, read once before anything else runs (`hided/src/role.rs`): no argument at all is the daemon, `core-login`, alone or with an absolute `--state-dir`, is the daemon as a login item starts it (a moved core's or a paired machine's), each other role in the table takes its own words and refuses the ones it does not know, `--version` and `--help` print and end without reading the environment, and any other argument is refused with exit 2 before an owner watch, a state folder, a lock or a log is touched, so a stray argument on a device can never start a second core there (`hided/tests/it/arguments.rs`).
One `hided` process runs one role at a time and may run two in its life (`hided/src/supervisor.rs`): a core that the import of an earlier engine's save starts again, and a node that becomes its machine's own core once it is split from the core it dialed ([Splitting a moved core's two machines](0040-splitting-a-moved-core.md#splitting-a-moved-cores-two-machines)).
A role's end and the process's stop request are each level-triggered (`hided/src/ending.rs`), because the process outlives its roles: a `Notify` dropped what no task was waiting for, so a stop that came while the supervisor was busy was lost and the old role's listeners and their core outlived the role.
The signal handlers are installed once, before the first role runs, and every wait of the supervisor selects on the stop.
`hided` runs the daemon through one function, `hided::run_daemon_process`, and `hide serve` and `hide dev` run the `hided` beside them in their own stead (`hide_platform::process::stand_in`), so `hide` links no daemon; the function waits at most a second at its exit for blocking work a stop left behind (`EXIT_WITHIN`), and logs `daemon.exit_bound_reached` once when that second ran out with work still running; the exit code stays the roles' result, since they ended and saved.
Every Tokio runtime an owner can let go on another thread or under a lock, or that a function builds and lets go when it returns (a daemon's, a device link's, a `hide` command's request, a peer check's), is a `hide_node::runtime::OwnedRuntime`, never dropped plainly: let go, it ends without waiting, on any thread and under any lock, so a link the core lets go while it holds `Mutex<Runtime>` holds nothing (with-hide/hide#2635), and `OwnedRuntime::end` is the one bounded wait, the daemon's exit.
A process's own `#[tokio::main]` runtime that drains its tasks within its own bound before `main` returns ends with the process and is not one of them: the relay server's (`hide-relay`), whose `Relay::run` drains or aborts every connection task within `SHUTDOWN_TIMEOUT` and which runs no blocking-pool task.
The one task a link's runtime runs on its blocking pool is its writer's write while the link is lines; once its node greeted it, the carrier is written and read by the multiplexer's two threads (`link-mux-out`, `link-mux-frames`, `hide-peer/src/mux/streams.rs`) and the runtime builds no other. The link's end frees whichever it has: a stream link shuts its stream, and a child link closes the child's input and ends its tree after `CHILD_EXIT_GRACE`.
The role that ends closes each of its sockets with 1012 (`role_ended`, through `AppState::role_ended`), so a window reconnects to the role mounted next on the same seat, address and token.
A core is stopped or counted as running only by a pid its state proves by the start the kernel reports for it now (`DaemonState::is_proven_running`), so a pid another process took since is never signalled; a state that proves nothing leaves the instance lock to decide.
The one-release kit retirement stage is `hide-kit/src/coordination_retirement.rs`; it does not start a resident service.
It reads legacy v1 and current Hide-only v2 Sasu registries without importing them, checks their retained run states, and refuses if the authoritative revision disappears after selection.
After reboot, hided and its watches start with the app; no login automatic start is added.
An app exit preserves service ownership, but a reboot ends the prior daemon, pane holders and helper processes; persisted layout/session references are not continued execution or proof that an agent completed its task.
hided's replacement checks the named daemon's health and process identity before signalling it, and leaves pane processes alone (`cli.rs::connect`, `cli.rs::stop_daemon`).
The device helper admits 4 running requests and 32 queued requests on the core connection; revocation's drain bound is 250 s, while each call has its own deadline (`hide-node/src/ssh/host.rs`, `hide-host/src/serve.rs`).
A device has one connection, the `ssh` child whose standard streams are the node's link, and the device's engine, files, Git, terminals and pages are that link's calls and streams; its pane service holds at most sixteen callers and eight streams, and at most four devices dial at once (`MAX_DIALING`, `hide-node/src/ssh/device.rs`).
Desktop CLI children, attach streams, provider children and bridge helpers have narrower owners than these session services; their cleanup and budget belong to their existing feature sections and the [resident work ledger](../PERFORMANCE_TESTING.md#resident-ticks-timers-and-watchers).

### A panic in the daemon

The daemon goes on after a panic: the piece of work that panicked is given up alone, and neither a worker nor the process ends (`hide-core/src/recover.rs`).
It never ends itself to be started again, because most daemons have nobody who would start them:

| How the daemon was started | Who starts it again after it ends |
| --- | --- |
| By a window (`hide connect`), the usual start | Nobody. A window that lost its daemon only looks for a running one (`host.ts`, `lost`); it starts one on Retry, a second launch or a Dock click |
| By a login item (a paired machine's core) | The login item, after ten seconds, while the keep-alive marker exists |
| By a command, with no window | Nobody |

The one way a daemon asks for its own restart, `holder_restart`, is admitted once in ten minutes, and a restart ends every running Hide Bot turn, screen and device connection, which one failed Git read is not worth.
So nothing restarts in a loop after a panic, and the panes, which their holders run, are not touched.

- Every panic of the process is one `core.panicked` record in the diagnostic log with the thread's name, the place (`file:line`) and how often that thread has panicked there, at its 1st, 2nd, 4th, 8th... time, so a repeating one cannot push the rest of the log out.
  The panic's message can hold a person's words, so it stays on stderr alone, as before.
- A lock that a panic poisoned is taken all the same (`recover::lock`), which also clears the poison, so a place that still reads it as a failure works again within the next pass of any worker.
  `scripts/check-poisoned-locks.py` counts those places in every crate the daemon runs, per file, against a baseline that only goes down; a crate below `hide-core` takes the lock with `PoisonError::into_inner`, since it cannot call `recover`.
- A worker that lives as long as the core runs again after its own panic (`recover::Resident`): after 1 s, then twice as long each time up to 60 s, and after 1 s again once a run lasted a minute.
  What the next run cannot read again is kept outside the run: the doorbell's rings, the fetches under way, the facts handed to the links worker, the missions' histories.
  Joining it, which its owner does at the core's stop, ends a rest at once and gives the work one last run, so a save that waited is still written.
- The delivery store cannot tell what the pass that panicked kept, so its next run reads the file first, as after a save in doubt.
- A write of a store's file that panics is a failed write: the value waits for the next save, and whoever waits for it is told.
- The core's owner thread gives up the one command that panicked, whose caller hears that no reply came, and takes the next one.
- A worker whose owner already notices its end keeps that rule: a Hide Bot seat's runner, the labels' saver and a machine's guardrails writer are started again by the next work for them.

What this leaves, accepted:

- An event that panics halfway leaves the runtime half changed, and nothing checks it as a whole before it is saved.
  The letter ledger is safe: each change is made on a copy, checked and written before it is published.
  The UI state, the missions and the Hide Bot stores are written from the runtime as it is, so the half of the event that ran is saved by their next save; their readers refuse or set aside only what does not decode.
- Work started once for one answer that panics is recorded but not settled, so its "under way" mark stays until the core starts again: a memory read or a thread's activity look, and also work that carries the person's own, such as a waiting input line being typed, a file save or a mission's report letter.
