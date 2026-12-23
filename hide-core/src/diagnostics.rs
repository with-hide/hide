//! One bounded, nonblocking queue keeps diagnostic I/O out of the runtime lock.
//! The stderr line and the on-disk line are identical. Files live next to the
//! app's state in Logs, so a suffixed development instance owns separate logs.
//! A process drains the queue before it exits ([`drain`]), within a bound, so
//! the records it wrote last are on disk; a panic out of `main` and a SIGKILL
//! are not covered, and what was queued then is lost.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const FILE_LIMIT: u64 = 1024 * 1024;
const LINE_LIMIT: usize = 64 * 1024;
const QUEUE: usize = 512;
/// How long [`drain`] waits for the writers before the process exits anyway,
/// so a stalled disk cannot hold the exit.
const DRAIN_WITHIN: Duration = Duration::from_secs(1);
static SINK: OnceLock<Mutex<Option<DiagnosticSink>>> = OnceLock::new();
/// The writers this process started that may still be writing: the current
/// sink's and those an `install` replaced, which end once they have written
/// what they hold.
static WRITERS: OnceLock<Mutex<Vec<WriterEnd>>> = OnceLock::new();

#[derive(Clone)]
struct DiagnosticSink {
    sender: SyncSender<serde_json::Value>,
    dropped: Arc<AtomicU64>,
}

/// Disconnects when its writer thread has written its queue and returned,
/// or unwound.
struct WriterEnd(mpsc::Receiver<()>);

impl WriterEnd {
    fn running(&self) -> bool {
        matches!(self.0.try_recv(), Err(mpsc::TryRecvError::Empty))
    }

    /// Whether the writer ended by `deadline`.
    fn ended_by(&self, deadline: Instant) -> bool {
        matches!(
            self.0
                .recv_timeout(deadline.saturating_duration_since(Instant::now())),
            Err(mpsc::RecvTimeoutError::Disconnected)
        )
    }
}

/// Emits one JSON record. The argument is a `serde_json::Value`, so a line
/// that is not JSON cannot be written; the sink never has to parse its input.
#[macro_export]
macro_rules! diagnostic {
    ($value:expr) => {
        $crate::diagnostics::emit($value)
    };
}

/// Sends every record to the Logs file beside `state_path`: the core's, or
/// a node-role daemon's, which has no core to install it. The records of the
/// code below the core (`hide_platform::diagnostic!`: the platform layer, the
/// kit, the node host, the peer link) go to the same log, from the first
/// install on, so no start path of the daemon has to say so again, and so
/// does every panic of the process (`recover`).
#[cfg(not(test))]
pub fn install(state_path: &Path) -> io::Result<()> {
    static BELOW: std::sync::Once = std::sync::Once::new();
    BELOW.call_once(|| {
        hide_platform::diagnostic::install(emit);
        crate::recover::record_panics();
    });
    let directory = state_path
        .parent()
        .ok_or_else(|| io::Error::other("state path has no parent"))?
        .join("Logs");
    let (sink, end) = start_writer(directory)?;
    {
        let mut writers = lock(writer_ends());
        writers.retain(WriterEnd::running);
        writers.push(end);
    }
    // A process normally owns one core. Replacing the active sink also makes
    // destroy-and-create cycles bind diagnostics to the new core's state path
    // instead of keeping the first path for the rest of the process lifetime.
    // The sink replaced here is dropped, so its writer ends once it has
    // written what it holds.
    *lock(sink_slot()) = Some(sink);
    Ok(())
}

/// Ends every writer this process started, once each has written what it
/// holds, within [`DRAIN_WITHIN`]; answers whether all ended. Called once,
/// just before the process exits: a record after it goes to stderr at once,
/// as before [`install`]. A writer still running at the bound is named by
/// one `diagnostics.drain_timed_out` line on stderr, and the exit goes on.
pub fn drain() -> bool {
    let sink = lock(sink_slot()).take();
    let writers = std::mem::take(&mut *lock(writer_ends()));
    let running = end_writers(sink, &writers, DRAIN_WITHIN);
    if running > 0 {
        write_stderr_line(
            &serde_json::json!({
                "kind": "diagnostics.drain_timed_out",
                "writers": running,
                "within_ms": DRAIN_WITHIN.as_millis() as u64,
            })
            .to_string(),
        );
    }
    running == 0
}

/// Drops `sink` and waits for `writers` until one deadline `within` from
/// now; answers how many were still running at it.
fn end_writers(sink: Option<DiagnosticSink>, writers: &[WriterEnd], within: Duration) -> usize {
    drop(sink);
    let deadline = Instant::now() + within;
    writers
        .iter()
        .filter(|writer| !writer.ended_by(deadline))
        .count()
}

/// A writer thread appending each queued record to `directory`'s log, and
/// the end it reports once its queue's last sender is dropped and it has
/// written what the queue held.
fn start_writer(directory: PathBuf) -> io::Result<(DiagnosticSink, WriterEnd)> {
    let writer = RotatingLog::open(directory, FILE_LIMIT)?;
    let (sender, receiver) = mpsc::sync_channel::<serde_json::Value>(QUEUE);
    let (ended, end) = mpsc::channel::<()>();
    let dropped = Arc::new(AtomicU64::new(0));
    let writer_dropped = Arc::clone(&dropped);
    std::thread::Builder::new()
        .name("diagnostics".into())
        .spawn(move || {
            // Dropped when this thread returns or unwinds, which is the end
            // `drain` waits for.
            let _ended = ended;
            let mut writer = writer;
            let mut write_failed = false;
            for message in receiver {
                let dropped = writer_dropped.swap(0, Ordering::Relaxed);
                let overflow = (dropped > 0).then(|| {
                    serde_json::json!({
                        "kind": "diagnostics.queue_overflow", "dropped": dropped
                    })
                });
                for raw in overflow.into_iter().chain(std::iter::once(message)) {
                    let line = diagnostic_line(raw);
                    write_stderr_line(&line);
                    match writer.append(&line) {
                        Ok(()) => write_failed = false,
                        Err(error) if !write_failed => {
                            write_stderr_line(&diagnostic_line(serde_json::json!({
                                "kind": "diagnostics.write_failed", "message": error.to_string()
                            })));
                            write_failed = true;
                        }
                        Err(_) => {}
                    }
                }
            }
        })?;
    Ok((DiagnosticSink { sender, dropped }, WriterEnd(end)))
}

#[cfg(test)]
thread_local! {
    static CAPTURED: std::cell::RefCell<Option<Vec<serde_json::Value>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `body` and returns, beside its result, every record it emitted on
/// this thread, so a test can assert a reported shortfall; the records still
/// reach stderr.
#[cfg(test)]
pub(crate) fn capture<T>(body: impl FnOnce() -> T) -> (T, Vec<serde_json::Value>) {
    CAPTURED.with(|captured| *captured.borrow_mut() = Some(Vec::new()));
    let value = body();
    let records = CAPTURED
        .with(|captured| captured.borrow_mut().take())
        .unwrap_or_default();
    (value, records)
}

/// Public so the daemon that owns this core can record its own events in the
/// same Logs file; a detached daemon's stderr goes nowhere.
pub fn emit(record: serde_json::Value) {
    #[cfg(test)]
    CAPTURED.with(|captured| {
        if let Some(records) = captured.borrow_mut().as_mut() {
            records.push(record.clone());
        }
    });
    let sink = lock(sink_slot()).clone();
    if let Some(sink) = sink {
        if sink.sender.try_send(record).is_err() {
            sink.dropped.fetch_add(1, Ordering::Relaxed);
        }
    } else {
        write_stderr_line(&diagnostic_line(record));
    }
}

/// Writes one record to the Logs file beside `state_path` at once, before
/// any core exists: a daemon that refuses to start leaves its reason where
/// its operator reads, since a detached daemon's stderr goes nowhere, and a
/// record written this way is on disk even when [`drain`] ran out of time.
pub fn record_now(state_path: &Path, record: serde_json::Value) -> io::Result<()> {
    let line = diagnostic_line(record);
    write_stderr_line(&line);
    let directory = state_path
        .parent()
        .ok_or_else(|| io::Error::other("state path has no parent"))?
        .join("Logs");
    RotatingLog::open(directory, FILE_LIMIT)?.append(&line)
}

/// The newest record in the Logs file beside `state_path` that `wanted`
/// accepts, so a process that started another can read why it stopped.
pub fn newest_record(
    state_path: &Path,
    wanted: impl Fn(&serde_json::Value) -> bool,
) -> Option<serde_json::Value> {
    let text = fs::read_to_string(state_path.parent()?.join("Logs").join("core.jsonl")).ok()?;
    text.lines()
        .rev()
        .filter_map(|line| serde_json::from_str(line).ok())
        .find(|record| wanted(record))
}

fn sink_slot() -> &'static Mutex<Option<DiagnosticSink>> {
    SINK.get_or_init(|| Mutex::new(None))
}

fn writer_ends() -> &'static Mutex<Vec<WriterEnd>> {
    WRITERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[allow(
    clippy::disallowed_methods,
    reason = "the write below ignores its result, so a stderr that cannot be written loses the line and never unwinds the caller"
)]
fn write_stderr_line(message: &str) {
    write_line(&mut io::stderr().lock(), message);
}

/// Writes `message` and a newline to `out` in one call, and answers nothing:
/// a stderr that cannot be written (a full disk behind a login item's
/// `core.log`, a closed pipe) loses the line and never unwinds the caller,
/// which may hold a lock. `eprintln!` panics on that failure.
fn write_line(out: &mut impl Write, message: &str) {
    // Attach children inherit stderr, so build each complete JSONL record before
    // taking the process-local lock and writing it to the shared descriptor.
    let mut line = String::with_capacity(message.len() + 1);
    line.push_str(message);
    line.push('\n');
    let _ = out.write_all(line.as_bytes());
}

/// Mask before serialization so quotes and backslashes cannot hide values,
/// and JSON types, record boundaries and declared correlation IDs survive.
/// Installed sinks do this on the existing writer, outside the runtime lock;
/// queue capacity, line cap and notification fan-out stay unchanged.
fn diagnostic_line(mut record: serde_json::Value) -> String {
    fn mask(value: &mut serde_json::Value, field: &str) {
        match value {
            serde_json::Value::String(text) => {
                *text = hide_memory::redact_diagnostic_field(text, field)
            }
            serde_json::Value::Array(values) => values.iter_mut().for_each(|value| mask(value, "")),
            serde_json::Value::Object(fields) => {
                for (name, value) in fields {
                    if hide_memory::is_secret_field(name) {
                        *value = serde_json::Value::String("[redacted]".into());
                    } else {
                        mask(value, name);
                    }
                }
            }
            _ => {}
        }
    }
    mask(&mut record, "");
    let line = record.to_string();
    if line.len() > LINE_LIMIT {
        serde_json::json!({"kind":"diagnostics.line_too_large", "bytes":line.len()}).to_string()
    } else {
        line
    }
}

struct RotatingLog {
    directory: PathBuf,
    file: File,
    size: u64,
    limit: u64,
    /// The record being written, kept between appends so a record costs a
    /// copy into it and no allocation once it fits the longest record seen.
    record: Vec<u8>,
}

impl RotatingLog {
    fn open(directory: PathBuf, limit: u64) -> io::Result<Self> {
        hide_platform::fs::private::create_dir_all(&directory)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(directory.join("core.jsonl"))?;
        let size = file.metadata()?.len();
        Ok(Self {
            directory,
            file,
            size,
            limit,
            record: Vec::new(),
        })
    }

    fn append(&mut self, line: &str) -> io::Result<()> {
        if self.size + line.len() as u64 + 1 > self.limit {
            fs::rename(
                self.directory.join("core.jsonl"),
                self.directory.join("core.previous.jsonl"),
            )?;
            self.file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(self.directory.join("core.jsonl"))?;
            self.size = 0;
        }
        // The line and its newline go to the file in one `write_all`: a
        // refusal's `record_now` and the writer thread append to the same
        // file, and `writeln!` sends them as two writes another record can
        // land between. An append to a regular file takes the whole buffer;
        // `write_all` writes again only after a short write.
        self.record.clear();
        self.record.extend_from_slice(line.as_bytes());
        self.record.push(b'\n');
        self.file.write_all(&self.record)?;
        self.size += self.record.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_the_stderr_cannot_take_is_lost_without_unwinding_the_caller() {
        struct Full;
        impl std::io::Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::from_raw_os_error(28))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::from_raw_os_error(28))
            }
        }
        let unwound = std::panic::catch_unwind(|| {
            write_line(&mut Full, "{\"kind\":\"x\"}");
            write_line(&mut Full, "{\"kind\":\"y\"}");
        });
        assert!(unwound.is_ok(), "a failed write must not panic its caller");
        let mut taken = Vec::new();
        write_line(&mut taken, "{\"kind\":\"x\"}");
        assert_eq!(
            taken, b"{\"kind\":\"x\"}\n",
            "a working writer still gets one whole line"
        );
    }

    /// Run the public entrypoints in a fresh process: stderr is a real pipe,
    /// and no process-global sink can interfere with another test's logs.
    #[test]
    fn diagnostics_mask_stderr_and_disk_at_every_entrypoint() {
        const PROBE: &str = "HIDE_TEST_DIAGNOSTIC_PROBE";
        if let Some(directory) = std::env::var_os(PROBE) {
            let directory = PathBuf::from(directory);
            let state_path = directory.join("core-state.json");
            let cases: serde_json::Value = serde_json::from_str(include_str!(
                "../../contracts/fixtures/diagnostic-redaction.json"
            ))
            .unwrap();
            let field_cases: serde_json::Value = serde_json::from_str(include_str!(
                "../../contracts/fixtures/diagnostic-fields.json"
            ))
            .unwrap();
            let record = |kind: &str| {
                serde_json::json!({
                    "kind": kind, "pid": 42, "retry": false,
                "password": "q7Z", "accessToken": "opaque-private-value",
                "headers": {"Authorization": "Basic cXVpZXQ6c2VjcmV0", "Cookie": "session=opaque"},
                    "nested": {
                        "messages": cases.as_array().unwrap().iter().map(|case| case["input"].as_str().map(str::to_owned).unwrap_or_else(|| case["input"].as_array().unwrap().iter().map(|part| part.as_str().unwrap()).collect::<String>())).collect::<Vec<_>>(),
                        "node": ["0123456789abcdef0123456789abcdef"],
                        "password": {"node": "0123456789abcdef0123456789abcdef"}
                    },
                    "identity_records": field_cases.as_array().unwrap().iter().map(|case| case["input"].clone()).collect::<Vec<_>>()
                })
            };
            emit(record("before_install"));
            record_now(&state_path, record("record_now")).unwrap();
            let (sink, end) = start_writer(directory.join("Logs")).unwrap();
            *lock(sink_slot()) = Some(sink);
            emit(record("queued"));
            assert_eq!(
                end_writers(lock(sink_slot()).take(), &[end], Duration::from_secs(10)),
                0
            );
            emit(record("after_drain"));
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "diagnostics::tests::diagnostics_mask_stderr_and_disk_at_every_entrypoint",
                "--nocapture",
            ])
            .env(PROBE, folder.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        let disk = fs::read_to_string(folder.path().join("Logs/core.jsonl")).unwrap();
        let cases: serde_json::Value = serde_json::from_str(include_str!(
            "../../contracts/fixtures/diagnostic-redaction.json"
        ))
        .unwrap();
        let expected: Vec<_> = cases
            .as_array()
            .unwrap()
            .iter()
            .map(|case| case["expected"].clone())
            .collect();
        let field_cases: serde_json::Value = serde_json::from_str(include_str!(
            "../../contracts/fixtures/diagnostic-fields.json"
        ))
        .unwrap();
        let expected_fields: Vec<_> = field_cases
            .as_array()
            .unwrap()
            .iter()
            .map(|case| case["expected"].clone())
            .collect();
        let parse = |text: &str| {
            text.lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .collect::<Vec<_>>()
        };
        let records = parse(&stderr);
        assert_eq!(
            records
                .iter()
                .map(|record| record["kind"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["before_install", "record_now", "queued", "after_drain"]
        );
        for record in &records {
            assert_eq!(record["nested"]["messages"], serde_json::json!(expected));
            // A field's name does not grant context to array strings, and
            // credential context removes an entire nested value first.
            assert_eq!(record["nested"]["node"], serde_json::json!(["[redacted]"]));
            assert_eq!(record["nested"]["password"], "[redacted]");
            assert_eq!(
                record["identity_records"],
                serde_json::json!(expected_fields)
            );
            assert_eq!(record["pid"], 42);
            assert_eq!(record["retry"], false);
            for name in ["password", "accessToken"] {
                assert_eq!(record[name], "[redacted]");
            }
            assert_eq!(record["headers"]["Authorization"], "[redacted]");
            assert_eq!(record["headers"]["Cookie"], "[redacted]");
        }
        assert_eq!(parse(&disk), records[1..3]);
    }

    #[test]
    fn diagnostics_rotate_without_splitting_json_records() {
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().to_path_buf();
        let mut log = RotatingLog::open(directory.clone(), 256).unwrap();
        for n in 0..100 {
            log.append(&serde_json::json!({"kind":"test", "n":n}).to_string())
                .unwrap();
        }
        for name in ["core.jsonl", "core.previous.jsonl"] {
            let bytes = fs::read_to_string(directory.join(name)).unwrap();
            assert!(bytes.len() <= 256);
            for line in bytes.lines() {
                assert!(serde_json::from_str::<serde_json::Value>(line).is_ok());
            }
        }
        assert!(
            fs::read_to_string(directory.join("core.jsonl"))
                .unwrap()
                .contains("99")
        );
    }

    /// A refusal written with `record_now` while the writer thread appends
    /// (issue hide-private#119): each record stays one line of its own.
    #[test]
    fn two_writers_of_one_log_never_split_each_others_records() {
        let folder = tempfile::tempdir().unwrap();
        let writers: Vec<_> = ["thread", "record_now"]
            .into_iter()
            .map(|writer| {
                let mut log = RotatingLog::open(folder.path().to_path_buf(), FILE_LIMIT).unwrap();
                std::thread::spawn(move || {
                    for n in 0..2000 {
                        log.append(&serde_json::json!({"writer": writer, "n": n}).to_string())
                            .unwrap();
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let text = fs::read_to_string(folder.path().join("core.jsonl")).unwrap();
        let records: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("split: {line}")))
            .collect();
        assert_eq!(records.len(), 4000);
    }

    #[test]
    fn a_drain_returns_once_every_writer_wrote_all_it_held() {
        let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        // The first sink is replaced, as a second `install` replaces it; the
        // second is the current one. Each holds a full queue.
        let (replaced, replaced_end) = start_writer(folders[0].path().to_path_buf()).unwrap();
        let (current, current_end) = start_writer(folders[1].path().to_path_buf()).unwrap();
        for sink in [&replaced, &current] {
            for n in 0..QUEUE {
                sink.sender
                    .try_send(serde_json::json!({"kind": "test", "n": n}))
                    .unwrap();
            }
        }
        assert!(replaced_end.running() && current_end.running());
        drop(replaced);
        let writers = [replaced_end, current_end];
        // Only a hang guard: the drain answers once both writers ended.
        assert_eq!(
            end_writers(Some(current), &writers, Duration::from_secs(10)),
            0
        );
        assert!(writers.iter().all(|writer| !writer.running()));
        for folder in &folders {
            let written: Vec<u64> = fs::read_to_string(folder.path().join("core.jsonl"))
                .unwrap()
                .lines()
                .map(|line| {
                    serde_json::from_str::<serde_json::Value>(line).unwrap()["n"]
                        .as_u64()
                        .unwrap()
                })
                .collect();
            assert_eq!(written, (0..QUEUE as u64).collect::<Vec<_>>());
        }
    }
}
