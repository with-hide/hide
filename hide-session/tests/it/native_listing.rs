//! What a catalog listing keeps of a Pi or omp session between two calls:
//! the facts its bytes gave, while the file is unchanged, and never the
//! proof that the file is that session's.

use std::fs;
use std::path::{Path, PathBuf};

use hide_session::{Agent, ProjectSession, SessionAvailability, SessionCatalog};

use crate::adapters::{omp, pi};

const REQUEST: &str = "요청 보기를 만들어줘";
/// As many bytes as [`REQUEST`], so the file keeps its length.
const OTHER_REQUEST: &str = "요청 보기를 지워줘요";

struct Store {
    home: tempfile::TempDir,
    cwd: PathBuf,
    path: PathBuf,
    agent: Agent,
}

fn stores() -> [Store; 2] {
    let omp = omp::Native::new();
    let pi = pi::Native::new();
    [
        Store {
            cwd: PathBuf::from(omp.request.cwd.unwrap()),
            home: omp.home,
            path: omp.path,
            agent: Agent::Omp,
        },
        Store {
            home: pi.home,
            cwd: pi.cwd,
            path: pi.path,
            agent: Agent::Pi,
        },
    ]
}

impl Store {
    fn list(&self) -> Vec<ProjectSession> {
        let project = hide_project::resolve(&self.cwd, "local").unwrap();
        SessionCatalog::new(&hide_session::Accounts::new(self.home.path()), "local")
            .project_sessions(&project)
            .unwrap()
            .sessions
    }

    /// The one session listed, its first request and how many events.
    fn shown(&self) -> (String, bool, usize) {
        let sessions = self.list();
        assert_eq!(sessions.len(), 1, "{:?}", self.agent);
        assert_eq!(sessions[0].availability, SessionAvailability::Available);
        let request = sessions[0].first_human_request.as_deref().unwrap();
        (
            sessions[0].id.clone(),
            request.starts_with(REQUEST),
            sessions[0].event_count,
        )
    }

    fn body(&self) -> String {
        fs::read_to_string(&self.path).unwrap()
    }

    /// Other words of the same length written in place, with the time of the
    /// last write put back: a change only a read of the bytes can see.
    fn rewrite_unseen(&self) {
        let modified = fs::metadata(&self.path).unwrap().modified().unwrap();
        assert_eq!(REQUEST.len(), OTHER_REQUEST.len());
        let body = self.body().replace(REQUEST, OTHER_REQUEST);
        assert!(body.contains(OTHER_REQUEST));
        fs::write(&self.path, body).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&self.path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }

    fn refusal(&self) -> String {
        let sessions = self.list();
        assert_eq!(sessions.len(), 1, "{:?}", self.agent);
        assert_eq!(sessions[0].first_human_request, None);
        assert_eq!(sessions[0].event_count, 0);
        match &sessions[0].availability {
            SessionAvailability::Unavailable { reason } => reason.clone(),
            SessionAvailability::Available => panic!("{:?} was let through", self.agent),
        }
    }
}

#[test]
fn an_unchanged_session_is_not_read_again_and_a_changed_one_is() {
    for store in stores() {
        let first = store.shown();
        assert!(first.1);
        store.rewrite_unseen();
        assert_eq!(store.shown(), first, "{:?} was read again", store.agent);

        // One more record moves the stamp, and the whole file is read again.
        let record = store
            .body()
            .lines()
            .find(|line| line.contains(OTHER_REQUEST))
            .unwrap()
            .to_owned();
        fs::write(&store.path, format!("{}{record}\n", store.body())).unwrap();
        assert_eq!(store.shown(), (first.0, false, first.2 + 1));
    }
}

#[test]
fn a_replaced_session_is_listed_as_the_one_now_there_and_a_removed_one_is_gone() {
    for store in stores() {
        let (id, ..) = store.shown();
        let next = store.path.with_extension("next");
        let other = format!("{id}-next");
        fs::write(&next, store.body().replace(&id, &other)).unwrap();
        fs::rename(&next, &store.path).unwrap();
        assert_eq!(store.shown().0, other);

        fs::remove_file(&store.path).unwrap();
        assert!(store.list().is_empty());
    }
}

/// omp writes a new title into the fixed-size first line of the file.
#[test]
fn an_omp_title_written_in_place_is_listed() {
    let [store, _] = stores();
    let title = store.list()[0].title.clone().unwrap();
    let other = "요청 보기 지우기";
    let body = store.body().replacen(&title, other, 1);
    let modified = fs::metadata(&store.path).unwrap().modified().unwrap();
    fs::write(&store.path, body).unwrap();
    // A write as soon as this may share the first one's time on a file
    // system that keeps coarse times.
    fs::OpenOptions::new()
        .write(true)
        .open(&store.path)
        .unwrap()
        .set_modified(modified + std::time::Duration::from_secs(1))
        .unwrap();
    assert_eq!(store.list()[0].title.as_deref(), Some(other));
}

/// The file keeps its bytes, length and time of the last write, so only the
/// proof can tell that it is shared with another name.
#[test]
fn a_kept_session_whose_file_gained_a_second_name_is_refused_until_it_lost_it() {
    for store in stores() {
        let first = store.shown();
        let second = store.home.path().join("second-name");
        fs::hard_link(&store.path, &second).unwrap();
        assert_eq!(store.refusal(), "label_session_linked");
        fs::remove_file(&second).unwrap();
        assert_eq!(store.shown(), first);
    }
}

#[cfg(unix)]
#[test]
fn a_kept_session_reached_through_a_link_is_not_listed() {
    for store in stores() {
        store.shown();
        // The same file at the same path, its folder now a link to elsewhere.
        let folder = store.path.parent().unwrap();
        let moved = store.home.path().join("moved");
        fs::rename(folder, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, folder).unwrap();
        assert!(Path::new(&store.path).is_file());
        assert!(store.list().is_empty(), "{:?}", store.agent);
    }
}

#[cfg(unix)]
#[test]
fn a_kept_session_that_can_no_longer_be_opened_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    for store in stores() {
        store.shown();
        fs::set_permissions(&store.path, fs::Permissions::from_mode(0o000)).unwrap();
        // Root opens a file whatever its mode.
        if fs::File::open(&store.path).is_ok() {
            continue;
        }
        let listed = store.list();
        assert!(
            listed
                .iter()
                .all(|session| session.availability != SessionAvailability::Available),
            "{:?}: {listed:?}",
            store.agent
        );
    }
}
