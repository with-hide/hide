//! The speech model on disk (`hide_kit::layout::voice_models`): downloaded on
//! the first request only, resumed after an interruption, and used only once
//! its SHA-256 matched the pinned one.
//!
//! The folder holds the model under its own name once it is whole and
//! checked, `<name>.part` while it downloads, and `download.lock`. A file at
//! the model's name is always a checked one: a download writes the part
//! file, checks it, and only then renames it into place. A part file is kept
//! when the network fails, so the next download asks for the rest (HTTP
//! Range), and removed when its bytes turn out wrong.

use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// A model file pinned by its address and its contents.
#[derive(Clone, Copy, Debug)]
pub struct ModelSpec {
    /// The file's name in the models folder.
    pub file: &'static str,
    /// Where it is downloaded from: a fixed revision, never a branch.
    pub url: &'static str,
    /// Its SHA-256, lowercase hex.
    pub sha256: &'static str,
    /// Its size in bytes.
    pub size: u64,
}

/// The model dictation uses: Whisper large-v3-turbo, quantized to 5 bits,
/// from whisper.cpp's model repository at a fixed revision.
pub const DICTATION: ModelSpec = ModelSpec {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    size: 574_041_195,
};

/// How long one wait for the model's bytes may last before the download
/// stops; the next request resumes it.
const STALL: Duration = Duration::from_secs(30);
const LOCK: &str = "download.lock";
/// The longest a download waits for another daemon's download of the same
/// model.
const LOCK_WAIT: Duration = Duration::from_secs(60 * 60);

/// Where the model stands on this machine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelState {
    Missing,
    Downloading {
        percent: u8,
    },
    Ready,
    /// Ready, and being loaded for a session that started: the first
    /// session after a while waits for it, while its audio is kept.
    Loading,
    Failed(DownloadFailure),
}

/// Why a download stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DownloadFailure {
    /// Nothing arrived, or the server refused; what arrived is kept.
    Network,
    /// The bytes were not the pinned model; they were removed.
    Checksum,
    /// The file could not be written.
    Disk,
}

impl DownloadFailure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Checksum => "checksum",
            Self::Disk => "disk",
        }
    }
}

/// Why a model that was ready could not be used.
#[derive(Debug, Eq, PartialEq)]
pub enum UseFailure {
    /// The file is gone, or its bytes no longer match; it was removed and
    /// the model reads as missing.
    Changed,
}

type Listener = Box<dyn Fn(ModelState) + Send + Sync>;

/// What a store knows of its model, under one lock.
#[derive(Default)]
struct Known {
    /// `None` until the folder was read.
    state: Option<ModelState>,
    /// A download thread runs.
    fetching: bool,
    /// Its stop was asked and not taken back.
    stop: bool,
}

/// Why a download ended without the model.
enum Stop {
    /// The person stopped it.
    Asked,
    Failed(DownloadFailure),
}

impl From<DownloadFailure> for Stop {
    fn from(failure: DownloadFailure) -> Self {
        Self::Failed(failure)
    }
}

/// One model's folder and what is known of it in this process.
pub struct ModelStore {
    dir: PathBuf,
    spec: ModelSpec,
    stall: Duration,
    state: Mutex<Known>,
    /// Asks a download under way to stop; read between its reads, and
    /// settled under `state`'s lock ([`ModelStore::stop_confirmed`]).
    stopping: AtomicBool,
    /// The file at the model's name matched its SHA-256 in this process.
    checked: AtomicBool,
    /// A test's own model file, used as it is ([`ModelStore::fixed`]).
    fixed: Option<PathBuf>,
    listener: Listener,
}

impl ModelStore {
    /// The store for `spec` in `dir`, telling `listener` every change of
    /// the model's state.
    pub fn new(
        dir: PathBuf,
        spec: ModelSpec,
        listener: impl Fn(ModelState) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            dir,
            spec,
            stall: STALL,
            state: Mutex::new(Known::default()),
            stopping: AtomicBool::new(false),
            checked: AtomicBool::new(false),
            fixed: None,
            listener: Box::new(listener),
        })
    }

    /// A store of one model file a test supplies (`HIDE_TEST_VOICE_MODEL`):
    /// always ready, never downloaded and never checked, so a test runs a
    /// small model of its choice where dictation would run the pinned one.
    pub fn fixed(
        path: PathBuf,
        size: u64,
        listener: impl Fn(ModelState) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            dir: path.parent().map(Path::to_owned).unwrap_or_default(),
            spec: ModelSpec {
                file: "",
                url: "",
                sha256: "",
                size,
            },
            stall: STALL,
            state: Mutex::new(Known {
                state: Some(ModelState::Ready),
                ..Known::default()
            }),
            stopping: AtomicBool::new(false),
            checked: AtomicBool::new(true),
            fixed: Some(path),
            listener: Box::new(listener),
        })
    }

    #[cfg(test)]
    pub(crate) fn with_stall(mut self: Arc<Self>, stall: Duration) -> Arc<Self> {
        Arc::get_mut(&mut self)
            .expect("a store nobody shares yet")
            .stall = stall;
        self
    }

    pub fn spec(&self) -> ModelSpec {
        self.spec
    }

    /// The model's state, read from the folder the first time: a file at
    /// the model's name and size is ready, anything else missing.
    pub fn state(&self) -> ModelState {
        let mut known = self.lock_state();
        self.known_state(&mut known)
    }

    fn known_state(&self, known: &mut Known) -> ModelState {
        *known
            .state
            .get_or_insert_with(|| match fs::metadata(self.dir.join(self.spec.file)) {
                Ok(meta) if meta.is_file() && meta.len() == self.spec.size => ModelState::Ready,
                _ => ModelState::Missing,
            })
    }

    /// Starts downloading the model unless it is ready or already
    /// downloading, and answers its state after the request. A download
    /// asked to stop that has not stopped yet goes on instead.
    pub fn download(self: &Arc<Self>) -> ModelState {
        let mut known = self.lock_state();
        let now = self.known_state(&mut known);
        if matches!(now, ModelState::Ready | ModelState::Loading) {
            return now;
        }
        if known.fetching {
            known.stop = false;
            self.stopping.store(false, Ordering::Release);
            return now;
        }
        known.fetching = true;
        known.stop = false;
        self.stopping.store(false, Ordering::Release);
        let started = ModelState::Downloading { percent: 0 };
        known.state = Some(started);
        drop(known);
        (self.listener)(started);
        let store = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("voice-model".to_owned())
            .spawn(move || {
                let end = match store.fetch() {
                    Ok(()) => ModelState::Ready,
                    // The stop already said where the model stands.
                    Err(Stop::Asked) => return,
                    Err(Stop::Failed(failure)) => ModelState::Failed(failure),
                };
                store.lock_state().fetching = false;
                store.set(end);
            });
        // A thread the system refuses is out of resources, as a full disk
        // is; the person's next try is the same either way.
        if spawned.is_err() {
            self.lock_state().fetching = false;
            self.set(ModelState::Failed(DownloadFailure::Disk));
        }
        self.state()
    }

    /// Asks the download under way to stop. What arrived is kept for the
    /// next download to resume from, and the model reads as missing once
    /// the download stopped. Answers the state now.
    pub fn stop_download(&self) -> ModelState {
        let mut known = self.lock_state();
        if known.fetching {
            known.stop = true;
            self.stopping.store(true, Ordering::Release);
        }
        self.known_state(&mut known)
    }

    /// Says the model is being loaded for a session, when it is ready.
    pub(crate) fn loading(&self) {
        if self.state() == ModelState::Ready {
            self.set(ModelState::Loading);
        }
    }

    /// Says a load ended: ready again, unless the load found the file
    /// changed and said it is missing.
    pub(crate) fn loaded(&self) {
        if self.state() == ModelState::Loading {
            self.set(ModelState::Ready);
        }
    }

    /// Settles a stop the download saw asked for: it stops only when the
    /// request still stands, which a new download takes back, and then the
    /// model is missing, under one hold of the lock, so the next download
    /// starts a fetch of its own.
    fn stop_confirmed(&self) -> bool {
        let mut known = self.lock_state();
        if !known.stop {
            return false;
        }
        known.fetching = false;
        known.stop = false;
        let changed = known.state.replace(ModelState::Missing) != Some(ModelState::Missing);
        drop(known);
        if changed {
            (self.listener)(ModelState::Missing);
        }
        true
    }

    fn asked_to_stop(&self) -> bool {
        self.stopping.load(Ordering::Acquire) && self.stop_confirmed()
    }

    /// The model's path once its bytes are checked in this process: the
    /// first use reads the whole file again, so a file changed on disk since
    /// it was downloaded is never loaded.
    pub fn checked_path(&self) -> Result<PathBuf, UseFailure> {
        if let Some(path) = &self.fixed {
            return Ok(path.clone());
        }
        let path = self.dir.join(self.spec.file);
        if self.checked.load(Ordering::Acquire) && path.is_file() {
            return Ok(path);
        }
        match File::open(&path).and_then(digest) {
            Ok(sum) if sum == self.spec.sha256 => {
                self.checked.store(true, Ordering::Release);
                Ok(path)
            }
            _ => {
                let _ = fs::remove_file(&path);
                self.set(ModelState::Missing);
                Err(UseFailure::Changed)
            }
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, Known> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn set(&self, state: ModelState) {
        let changed = self.lock_state().state.replace(state) != Some(state);
        if changed {
            (self.listener)(state);
        }
    }

    /// Downloads the model into place, one download at a time across this
    /// account's daemons.
    fn fetch(&self) -> Result<(), Stop> {
        hide_platform::fs::private::create_dir_all(&self.dir).map_err(|_| DownloadFailure::Disk)?;
        let lock = hide_platform::fs::private::open_or_create_file(&self.dir.join(LOCK))
            .map_err(|_| DownloadFailure::Disk)?;
        // Another daemon of this account may be downloading the same file:
        // wait for it, then find the model in place. Its download fails
        // once nothing arrives for the stall bound, so a wait past
        // [`LOCK_WAIT`] is a holder that hung, reported as the network.
        let mut lock = Some(lock);
        let _held = loop {
            let file = lock.take().expect("the lock file, until it is held");
            let file_again = file.try_clone().map_err(|_| DownloadFailure::Disk)?;
            match hide_platform::fs::lock::lock_file(
                file,
                hide_platform::fs::lock::Mode::Exclusive,
                LOCK_WAIT,
                &|| self.stopping.load(Ordering::Acquire),
            ) {
                Ok(hide_platform::fs::lock::Waited::Locked(held)) => break held,
                Ok(hide_platform::fs::lock::Waited::Cancelled) => {
                    if self.stop_confirmed() {
                        return Err(Stop::Asked);
                    }
                    lock = Some(file_again);
                }
                Ok(hide_platform::fs::lock::Waited::TimedOut) => {
                    return Err(DownloadFailure::Network.into());
                }
                Err(_) => return Err(DownloadFailure::Disk.into()),
            }
        };
        let finished = self.dir.join(self.spec.file);
        if fs::metadata(&finished).is_ok_and(|meta| meta.len() == self.spec.size) {
            return Ok(());
        }
        let part = self.dir.join(format!("{}.part", self.spec.file));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&part)
            .map_err(|_| DownloadFailure::Disk)?;
        hide_platform::fs::private::restrict_to_owner(&part).map_err(|_| DownloadFailure::Disk)?;
        let mut have = file.metadata().map_err(|_| DownloadFailure::Disk)?.len();
        if have > self.spec.size {
            file.set_len(0).map_err(|_| DownloadFailure::Disk)?;
            have = 0;
        }
        if have < self.spec.size {
            have = self.receive(&mut file, have)?;
        }
        file.sync_all().map_err(|_| DownloadFailure::Disk)?;
        file.seek(SeekFrom::Start(0))
            .map_err(|_| DownloadFailure::Disk)?;
        let sum = digest(&mut file).map_err(|_| DownloadFailure::Disk)?;
        drop(file);
        if have != self.spec.size || sum != self.spec.sha256 {
            let _ = fs::remove_file(&part);
            return Err(DownloadFailure::Checksum.into());
        }
        fs::rename(&part, &finished).map_err(|_| DownloadFailure::Disk)?;
        self.checked.store(true, Ordering::Release);
        Ok(())
    }

    /// Appends the rest of the model to `file`, which holds `have` bytes,
    /// and answers how many it holds after.
    fn receive(&self, file: &mut File, mut have: u64) -> Result<u64, Stop> {
        let agent = hide_tls::https::download_agent(self.spec.url, None, self.stall);
        let mut request = agent.get(self.spec.url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request.call().map_err(|_| DownloadFailure::Network)?;
        match response.status().as_u16() {
            206 => {}
            // The server sent the whole file: start over.
            200 => {
                file.set_len(0).map_err(|_| DownloadFailure::Disk)?;
                have = 0;
            }
            _ => return Err(DownloadFailure::Network.into()),
        }
        file.seek(SeekFrom::Start(have))
            .map_err(|_| DownloadFailure::Disk)?;
        // One byte past the model's size is enough to know it is not the model.
        let mut body = response
            .body_mut()
            .as_reader()
            .take(self.spec.size - have + 1);
        let mut buffer = vec![0_u8; 64 * 1024];
        let mut shown = percent(have, self.spec.size);
        self.set(ModelState::Downloading { percent: shown });
        loop {
            if self.asked_to_stop() {
                let _ = file.sync_all();
                return Err(Stop::Asked);
            }
            let read = match body.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = file.sync_all();
                    return Err(DownloadFailure::Network.into());
                }
            };
            file.write_all(&buffer[..read])
                .map_err(|_| DownloadFailure::Disk)?;
            have += read as u64;
            if have > self.spec.size {
                return Ok(have);
            }
            let now = percent(have, self.spec.size);
            if now != shown {
                shown = now;
                self.set(ModelState::Downloading { percent: now });
            }
        }
        Ok(have)
    }
}

fn percent(have: u64, size: u64) -> u8 {
    (have.min(size) * 100 / size) as u8
}

fn digest(mut source: impl Read) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = source.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The digest of `path`, for a test that pins a model file of its own.
#[doc(hidden)]
pub fn file_digest(path: &Path) -> io::Result<String> {
    digest(File::open(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// How a test server answers a request.
    #[derive(Clone, Copy)]
    enum Serve {
        /// The bytes asked for, honoring Range.
        Whole,
        /// The bytes asked for, then a stop halfway with the connection
        /// held open.
        StopsHalfway,
        /// The whole file and Range ignored.
        IgnoresRange,
        /// Another file's bytes.
        Wrong,
    }

    /// A one-file HTTP server on loopback that answers each request as its
    /// next `Serve` says and records each request's Range header.
    struct Server {
        url: String,
        ranges: mpsc::Receiver<Option<String>>,
    }

    fn serve(body: Vec<u8>, plan: Vec<Serve>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.bin", listener.local_addr().unwrap());
        let (ranges_tx, ranges) = mpsc::channel();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for serve in plan {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = io::BufReader::new(stream.try_clone().unwrap());
                let mut range = None;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        range = Some(value.trim().trim_end_matches('-').to_owned());
                    }
                }
                ranges_tx.send(range.clone()).unwrap();
                let from: usize = match serve {
                    Serve::IgnoresRange => 0,
                    _ => range.as_deref().map_or(0, |from| from.parse().unwrap()),
                };
                let sent: Vec<u8> = match serve {
                    Serve::Wrong => vec![b'x'; body.len() - from],
                    _ => body[from..].to_vec(),
                };
                let status = if from > 0 {
                    "206 Partial Content"
                } else {
                    "200 OK"
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    sent.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                match serve {
                    Serve::StopsHalfway => {
                        stream.write_all(&sent[..sent.len() / 2]).unwrap();
                        stream.flush().unwrap();
                        // Held open, sending nothing more, until the
                        // server ends, while the next request is answered.
                        held.push(stream);
                    }
                    _ => {
                        let _ = stream.write_all(&sent);
                    }
                }
            }
        });
        Server { url, ranges }
    }

    fn spec_for(body: &[u8], url: &str) -> ModelSpec {
        let sum = digest(body).unwrap();
        ModelSpec {
            file: "model.bin",
            url: Box::leak(url.to_owned().into_boxed_str()),
            sha256: Box::leak(sum.into_boxed_str()),
            size: body.len() as u64,
        }
    }

    fn body() -> Vec<u8> {
        (0..3_000_000_u32).map(|i| (i % 251) as u8).collect()
    }

    /// A store whose every state goes to the returned receiver.
    fn store(dir: &Path, spec: ModelSpec) -> (Arc<ModelStore>, mpsc::Receiver<ModelState>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let store = ModelStore::new(dir.to_owned(), spec, move |state| {
            let _ = tx.lock().unwrap().send(state);
        })
        .with_stall(Duration::from_millis(300));
        (store, rx)
    }

    /// The states up to and including the download's end.
    fn until_end(states: &mpsc::Receiver<ModelState>) -> Vec<ModelState> {
        let mut seen = Vec::new();
        loop {
            let state = states.recv_timeout(Duration::from_secs(20)).unwrap();
            seen.push(state);
            if matches!(state, ModelState::Ready | ModelState::Failed(_)) {
                return seen;
            }
        }
    }

    #[test]
    fn a_model_is_downloaded_only_when_asked_with_progress_and_checked_into_place() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        let server = serve(body.clone(), vec![Serve::Whole]);
        let (store, states) = store(dir.path(), spec_for(&body, &server.url));
        assert_eq!(store.state(), ModelState::Missing);
        assert!(
            states.try_recv().is_err(),
            "reading the state fetches nothing"
        );
        assert_eq!(store.download(), ModelState::Downloading { percent: 0 });
        let seen = until_end(&states);
        assert_eq!(seen.last(), Some(&ModelState::Ready));
        let percents: Vec<u8> = seen
            .iter()
            .filter_map(|state| match state {
                ModelState::Downloading { percent } => Some(*percent),
                _ => None,
            })
            .collect();
        assert!(
            percents.windows(2).all(|pair| pair[0] <= pair[1]),
            "{percents:?}"
        );
        assert!(percents.len() > 10, "progress in steps: {percents:?}");
        assert_eq!(server.ranges.recv().unwrap(), None);
        assert_eq!(fs::read(dir.path().join("model.bin")).unwrap(), body);
        assert!(!dir.path().join("model.bin.part").exists());
        assert_eq!(store.checked_path().unwrap(), dir.path().join("model.bin"));
        // Ready: a second request downloads nothing.
        assert_eq!(store.download(), ModelState::Ready);
    }

    #[test]
    fn a_model_already_in_place_is_ready_without_a_download() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        fs::write(dir.path().join("model.bin"), &body).unwrap();
        let (store, states) = store(dir.path(), spec_for(&body, "http://127.0.0.1:9/never"));
        assert_eq!(store.state(), ModelState::Ready);
        assert!(store.checked_path().is_ok());
        assert!(states.try_recv().is_err());
    }

    #[test]
    fn an_interrupted_download_fails_visibly_and_the_next_request_resumes_it() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        let server = serve(body.clone(), vec![Serve::StopsHalfway, Serve::Whole]);
        let (store, states) = store(dir.path(), spec_for(&body, &server.url));
        store.download();
        assert_eq!(
            until_end(&states).last(),
            Some(&ModelState::Failed(DownloadFailure::Network))
        );
        let kept = fs::metadata(dir.path().join("model.bin.part"))
            .unwrap()
            .len();
        assert_eq!(kept, body.len() as u64 / 2);
        assert!(
            !dir.path().join("model.bin").exists(),
            "a partial file is never the model"
        );
        assert_eq!(store.state(), ModelState::Failed(DownloadFailure::Network));
        store.download();
        let seen = until_end(&states);
        assert_eq!(seen.first(), Some(&ModelState::Downloading { percent: 0 }));
        assert_eq!(seen.get(1), Some(&ModelState::Downloading { percent: 50 }));
        assert_eq!(seen.last(), Some(&ModelState::Ready));
        assert_eq!(server.ranges.recv().unwrap(), None);
        assert_eq!(server.ranges.recv().unwrap(), Some(kept.to_string()));
        assert_eq!(fs::read(dir.path().join("model.bin")).unwrap(), body);
    }

    #[test]
    fn a_server_that_ignores_the_range_starts_the_file_over() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        fs::write(dir.path().join("model.bin.part"), &body[..1_000]).unwrap();
        let server = serve(body.clone(), vec![Serve::IgnoresRange]);
        let (store, states) = store(dir.path(), spec_for(&body, &server.url));
        store.download();
        assert_eq!(until_end(&states).last(), Some(&ModelState::Ready));
        assert_eq!(fs::read(dir.path().join("model.bin")).unwrap(), body);
    }

    #[test]
    fn bytes_that_are_not_the_pinned_model_are_removed_and_never_used() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        let server = serve(body.clone(), vec![Serve::Wrong]);
        let (store, states) = store(dir.path(), spec_for(&body, &server.url));
        store.download();
        assert_eq!(
            until_end(&states).last(),
            Some(&ModelState::Failed(DownloadFailure::Checksum))
        );
        assert!(!dir.path().join("model.bin").exists());
        assert!(!dir.path().join("model.bin.part").exists());
    }

    #[test]
    fn a_stopped_download_reads_missing_and_a_new_request_downloads_again() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        let server = serve(body.clone(), vec![Serve::Whole]);
        let (store, states) = store(dir.path(), spec_for(&body, &server.url));
        // Another daemon is downloading: this one waits for the lock.
        std::fs::create_dir_all(dir.path()).unwrap();
        let other = File::create(dir.path().join(LOCK)).unwrap();
        other.lock().unwrap();
        store.download();
        assert_eq!(
            states.recv().unwrap(),
            ModelState::Downloading { percent: 0 }
        );
        store.stop_download();
        assert_eq!(
            states.recv_timeout(Duration::from_secs(20)).unwrap(),
            ModelState::Missing
        );
        assert_eq!(store.state(), ModelState::Missing);
        drop(other);
        store.download();
        assert_eq!(until_end(&states).last(), Some(&ModelState::Ready));
        assert_eq!(fs::read(dir.path().join("model.bin")).unwrap(), body);
    }

    #[test]
    fn a_test_s_own_model_file_is_ready_as_it_is_and_never_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tiny.bin");
        fs::write(&path, b"not the pinned model").unwrap();
        let store = ModelStore::fixed(path.clone(), 20, |_| {});
        assert_eq!(store.state(), ModelState::Ready);
        assert_eq!(store.download(), ModelState::Ready);
        assert_eq!(store.checked_path(), Ok(path));
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "nothing written"
        );
    }

    #[test]
    fn a_model_changed_on_disk_after_its_download_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let body = body();
        let mut changed = body.clone();
        changed[17] ^= 1;
        fs::write(dir.path().join("model.bin"), &changed).unwrap();
        let (store, states) = store(dir.path(), spec_for(&body, "http://127.0.0.1:9/never"));
        assert_eq!(
            store.state(),
            ModelState::Ready,
            "the size alone is read at first"
        );
        assert_eq!(store.checked_path(), Err(UseFailure::Changed));
        assert_eq!(states.try_recv().unwrap(), ModelState::Missing);
        assert!(!dir.path().join("model.bin").exists());
    }
}
