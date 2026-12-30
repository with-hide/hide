use super::*;
use crate::labels::analysis::LabelEnd;

/// Every request of a record, oldest first, across its flows.
fn requests(record: &SessionRecord) -> Vec<RecordedRequest> {
    record
        .flows
        .iter()
        .flat_map(|flow| flow.requests.iter().cloned())
        .collect()
}

fn session() -> SessionIdentity {
    SessionIdentity {
        device_id: "device-a".into(),
        agent: "codex".into(),
        session_id: "session-a".into(),
    }
}

#[test]
fn saved_display_metadata_survives_reopen_and_never_crosses_device_or_provider() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    origin_native(&mut store, &session(), "/repo", 1_000);
    let update = |at, goal: &str| LedgerUpdate::Metadata {
        session: session(),
        native_title: Some("native title".into()),
        manual_title: None,
        goal: Some(goal.into()),
        summary: "저장한 진행 요약".into(),
        created_prs: vec![("acme/project".into(), 7, 1_000)],
        at_unix_ms: at,
        analysed_start: Some(u64::MAX),
        analysed_end: Some(8),
    };
    store
        .apply_ledger_update(&update(2_000, "복원할 작업"))
        .unwrap();
    store
        .apply_ledger_update(&update(2_000, "복원할 작업"))
        .unwrap();
    store
        .apply_ledger_update(&update(1_000, "늦게 도착한 구형 라벨"))
        .unwrap();
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    let LedgerAnswer::Metadata(Some(saved)) =
        store.ledger_call(LedgerCall::Metadata(session())).unwrap()
    else {
        panic!("saved history missing")
    };
    assert_eq!(saved.goal.as_deref(), Some("복원할 작업"));
    assert_eq!(saved.summary, "저장한 진행 요약");
    assert_eq!(saved.native_title.as_deref(), Some("native title"));
    assert_eq!(saved.analysed_start, Some(u64::MAX));
    assert_eq!(saved.created_prs, [("acme/project".into(), 7, 1_000)]);
    for other in [
        SessionIdentity {
            device_id: "device-b".into(),
            ..session()
        },
        SessionIdentity {
            agent: "claude".into(),
            ..session()
        },
    ] {
        assert!(matches!(
            store.ledger_call(LedgerCall::Metadata(other)).unwrap(),
            LedgerAnswer::Metadata(None)
        ));
    }
    store
        .remove_sessions(&[super::super::SessionKey {
            device: session().device_id,
            agent: session().agent,
            id: session().session_id,
        }])
        .unwrap();
    assert!(
        matches!(
            store.ledger_call(LedgerCall::Metadata(session())).unwrap(),
            LedgerAnswer::Metadata(None)
        ),
        "existing retention owns metadata too"
    );
}

#[test]
fn acknowledged_metadata_retries_only_after_index_and_keeps_new_title_clears() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    let metadata = SessionMetadata {
        manual_title: Some("old name".into()),
        ..Default::default()
    };
    let save = |value: SessionMetadata, at| LedgerCall::SaveMetadata {
        session: session(),
        metadata: Box::new(value),
        at_unix_ms: at,
    };
    assert_eq!(
        store.ledger_call(save(metadata.clone(), 100)).unwrap_err(),
        "ledger_metadata_session_not_indexed"
    );
    origin_native(&mut store, &session(), "/repo", 1_000);
    assert!(matches!(
        store.ledger_call(save(metadata.clone(), 100)).unwrap(),
        LedgerAnswer::Metadata(Some(_))
    ));
    let renamed = SessionMetadata {
        manual_title: Some("new name".into()),
        ..Default::default()
    };
    store.ledger_call(save(renamed, 200)).unwrap();
    store
        .ledger_call(save(SessionMetadata::default(), 300))
        .unwrap();
    store.ledger_call(save(metadata, 100)).unwrap();
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    let LedgerAnswer::Metadata(Some(value)) =
        store.ledger_call(LedgerCall::Metadata(session())).unwrap()
    else {
        panic!("missing committed metadata")
    };
    assert!(
        value.manual_title.is_none(),
        "explicit clear survives reopen and late legacy import"
    );
}

fn origin_project(device: &str, repository: &str, epoch: u64) -> crate::links::ProjectFacts {
    crate::links::ProjectFacts {
        key: hide_project::project_id(device, std::path::Path::new("/repo")),
        device_id: device.into(),
        root: "/repo".into(),
        repository: Some(repository.into()),
        connection_epoch: epoch,
        ..Default::default()
    }
}

fn origin_native(store: &mut LinkStore, identity: &SessionIdentity, cwd: &str, at: u64) {
    // Native-reader boundary facts: the initial file read witnessed its first
    // timestamp. Incremental ledger Requests alone are not this witness.
    store
        .apply_answer(
            &identity.device_id,
            &hide_session::links::ReadAnswer {
                agent: hide_session::Agent::from_kind(&identity.agent).unwrap(),
                path: format!("/fixture/{}.jsonl", identity.session_id),
                checkpoint: None,
                has_more: false,
                rescanned: true,
                error: None,
                facts: hide_session::links::LinkFacts {
                    session_id: Some(identity.session_id.clone()),
                    cwd: Some(cwd.into()),
                    first_at_unix_ms: Some(at),
                    last_at_unix_ms: Some(at),
                    ..Default::default()
                },
            },
            "initial-native",
        )
        .unwrap();
}

fn origin_request(store: &mut LinkStore, identity: &SessionIdentity, at: u64) {
    origin_native(store, identity, "/repo", at);
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: identity.clone(),
            cwd: "/repo".into(),
            path: None,
            requests: vec![RecordedRequest {
                offset: 1,
                at_unix_ms: at,
                text: "Keep the original repository".into(),
                author: WorkAuthor::Operator,
                ..RecordedRequest::default()
            }],
        })
        .unwrap();
}

#[test]
fn native_node_paths_identify_fresh_original_work_but_not_history_or_a_sibling() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("repository");
    std::fs::create_dir(&root).unwrap();
    let root = hide_platform::fs::identity::canonical(root).unwrap();
    let wire_root = hide_platform::path::to_wire(&root).unwrap();
    let transcripts = home.path().join(".claude/projects");
    std::fs::create_dir_all(&transcripts).unwrap();
    let env = hide_host::serve::Env::standalone(Some(home.path().to_owned()));
    let (mut store, _) = LinkStore::open(&home.path().join("links.sqlite3")).unwrap();
    store
        .apply_project(
            &crate::links::ProjectFacts {
                key: "original".into(),
                device_id: "device-a".into(),
                root: wire_root.clone(),
                repository: Some("acme/original".into()),
                ..Default::default()
            },
            1_000,
        )
        .unwrap();
    for (id, cwd, timestamp, expected) in [
        (
            "fresh",
            root.clone(),
            "1970-01-01T00:00:02Z",
            Some("acme/original"),
        ),
        ("historical", root.clone(), "1970-01-01T00:00:00.999Z", None),
        (
            "sibling",
            root.with_file_name("repository-other"),
            "1970-01-01T00:00:02Z",
            None,
        ),
    ] {
        let file = transcripts.join(format!("{id}.jsonl"));
        // Native agents write the owning OS's cwd, including Windows '\\'.
        // The node answer must relate it to catalog paths without changing
        // the immutable birth window or accepting a prefix-only sibling.
        let record = serde_json::json!({
            "type": "user", "sessionId": id, "cwd": cwd,
            "timestamp": timestamp, "entrypoint": "cli",
            "origin": {"kind": "human"},
            "message": {"role": "user", "content": "Keep the original repository"}
        });
        std::fs::write(&file, format!("{record}\n")).unwrap();
        let answers: Vec<hide_session::links::ReadAnswer> = serde_json::from_value(
            hide_host::serve::handle_in(
                hide_node_link::protocol::Call::LinkRead {
                    requests: vec![hide_session::links::ReadRequest {
                        agent: hide_session::Agent::Claude,
                        path: file.to_string_lossy().into_owned(),
                        checkpoint: None,
                    }],
                },
                &env,
            )
            .unwrap(),
        )
        .unwrap();
        let answer = &answers[0];
        assert_eq!(answer.error, None);
        assert_eq!(
            answer.facts.cwd.as_deref(),
            Some(hide_platform::path::to_wire(&cwd).unwrap().as_str())
        );
        store
            .apply_answer_observed("device-a", answer, id, Some(3_000))
            .unwrap();
        let record = store
            .ledger_record(&SessionIdentity {
                device_id: "device-a".into(),
                agent: "claude".into(),
                session_id: id.into(),
            })
            .unwrap();
        assert_eq!(record.repository.as_deref(), expected, "{id}");
        assert_eq!(
            record.project.as_deref(),
            expected.map(|_| wire_root.as_str()),
            "{id}"
        );
    }
}

#[test]
fn repository_changes_preserve_original_session_identity_and_refuse_historical_guessing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/original", 0), 1_000)
        .unwrap();
    origin_request(&mut store, &session(), 2_000);
    store
        .apply_project(&origin_project("device-a", "acme/changed", 1), 3_000)
        .unwrap();
    assert_eq!(
        store
            .ledger_record(&session())
            .unwrap()
            .repository
            .as_deref(),
        Some("acme/original")
    );
    let historical = SessionIdentity {
        session_id: "historical".into(),
        ..session()
    };
    origin_request(&mut store, &historical, 2_000);
    assert_eq!(store.ledger_record(&historical).unwrap().repository, None);
    let fresh = SessionIdentity {
        session_id: "fresh".into(),
        ..session()
    };
    origin_request(&mut store, &fresh, 4_000);
    assert_eq!(
        store.ledger_record(&fresh).unwrap().repository.as_deref(),
        Some("acme/changed")
    );
    let other = SessionIdentity {
        device_id: "device-b".into(),
        session_id: "fresh".into(),
        ..session()
    };
    origin_request(&mut store, &other, 4_000);
    assert_eq!(store.ledger_record(&other).unwrap().repository, None);
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/changed", 1), 5_000)
        .unwrap();
    assert_eq!(
        store
            .ledger_record(&session())
            .unwrap()
            .repository
            .as_deref(),
        Some("acme/original")
    );
    assert_eq!(store.ledger_record(&historical).unwrap().repository, None);
    let gap = SessionIdentity {
        session_id: "during-stopped-writer".into(),
        ..session()
    };
    origin_request(&mut store, &gap, 4_500);
    assert_eq!(store.ledger_record(&gap).unwrap().repository, None);
}

#[test]
fn an_unknown_origin_is_not_filled_by_later_catalog_or_replayed_requests() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    origin_request(&mut store, &session(), 1_000);
    store
        .apply_project(&origin_project("device-a", "acme/today", 0), 2_000)
        .unwrap();
    origin_request(&mut store, &session(), 3_000);
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.repository, None);
    assert_eq!(record.project, None);
}

#[test]
fn recent_requests_before_historical_native_ingestion_cannot_prove_original_repository() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/today", 0), 2_000)
        .unwrap();
    request(&mut store, 3, "recent request from an old session");
    assert_eq!(store.ledger_record(&session()).unwrap().repository, None);
    origin_native(&mut store, &session(), "/repo", 1_000);
    assert_eq!(store.ledger_record(&session()).unwrap().repository, None);
}

#[test]
fn a_pruned_native_session_resuming_from_its_cursor_does_not_inherit_todays_repository() {
    pruned_native_session_resumes(false);
}

#[test]
fn a_pruned_native_session_replaced_under_the_same_identity_keeps_unknown_origin() {
    pruned_native_session_resumes(true);
}

fn pruned_native_session_resumes(replaced: bool) {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let native_dir = directory.path().join(".claude/projects/repo");
    std::fs::create_dir_all(&native_dir).unwrap();
    let file = native_dir.join("history.jsonl");
    let line = |at: u64| {
        serde_json::json!({"type":"user","sessionId":"history","cwd":"/repo","timestamp":jiff::Timestamp::from_millisecond(at as i64).unwrap().to_string(),"message":{"role":"user","content":"Historical work"}}).to_string()+"\n"
    };
    std::fs::write(&file, line(2_000)).unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/original", 0), 1_000)
        .unwrap();
    let read = |checkpoint| {
        hide_session::links::read(
            &hide_session::Accounts::new(directory.path()),
            &[hide_session::links::ReadRequest {
                agent: hide_session::Agent::Claude,
                path: file.to_string_lossy().into(),
                checkpoint,
            }],
        )
        .remove(0)
    };
    let first = read(None);
    assert!(first.error.is_none());
    assert!(first.checkpoint.is_some());
    store.apply_answer("device-a", &first, "first").unwrap();
    let identity = SessionIdentity {
        agent: "claude".into(),
        session_id: "history".into(),
        ..session()
    };
    assert_eq!(
        store
            .ledger_record(&identity)
            .unwrap()
            .repository
            .as_deref(),
        Some("acme/original")
    );
    let now = 3 * crate::links::DAY_MS;
    assert_eq!(
        store
            .prune(&|_| Some(1), "device-a", &mut |_| Ok(BTreeSet::new()), now)
            .unwrap()
            .len(),
        1
    );
    assert!(store.ledger_record(&identity).is_err());
    store
        .apply_project(&origin_project("device-a", "acme/today", 1), now)
        .unwrap();
    if replaced {
        let replacement = native_dir.join("replacement.jsonl");
        std::fs::write(&replacement, line(now + 1_000)).unwrap();
        std::fs::rename(replacement, &file).unwrap();
    } else {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap()
            .write_all(line(now + 1_000).as_bytes())
            .unwrap();
    }
    let resumed = read(first.checkpoint);
    assert_eq!(resumed.rescanned, replaced);
    assert!(resumed.facts.first_at_unix_ms.is_some_and(|at| at > now));
    store.apply_answer("device-a", &resumed, "resumed").unwrap();
    assert_eq!(store.ledger_record(&identity).unwrap().repository, None);
}

#[test]
fn native_birth_at_or_after_read_start_cannot_certify_a_repository() {
    for first_at in [2_000, 2_001] {
        let directory = tempfile::tempdir().unwrap();
        let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
        store
            .apply_project(&origin_project("device-a", "acme/original", 0), 1_000)
            .unwrap();
        let answer = hide_session::links::ReadAnswer {
            agent: hide_session::Agent::Codex,
            path: "/fixture/session-a.jsonl".into(),
            checkpoint: None,
            has_more: false,
            rescanned: true,
            error: None,
            facts: hide_session::links::LinkFacts {
                session_id: Some("session-a".into()),
                cwd: Some("/repo".into()),
                first_at_unix_ms: Some(first_at),
                last_at_unix_ms: Some(first_at),
                ..Default::default()
            },
        };
        store
            .apply_answer_observed("device-a", &answer, "read", Some(2_000))
            .unwrap();
        assert_eq!(store.ledger_record(&session()).unwrap().repository, None);
        store
            .apply_answer_observed("device-a", &answer, "replay", Some(3_000))
            .unwrap();
        assert_eq!(store.ledger_record(&session()).unwrap().repository, None);
    }
}

#[test]
fn a_return_to_the_same_repository_keeps_the_connection_edit_fence() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/original", 0), 1_000)
        .unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/original", 2), 3_000)
        .unwrap();
    origin_request(&mut store, &session(), 2_000);
    assert_eq!(store.ledger_record(&session()).unwrap().repository, None);
}

#[test]
fn a_v2_store_keeps_unknown_original_identity_after_current_project_discovery() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(super::super::SCHEMA).unwrap();
    connection.execute_batch(SCHEMA).unwrap();
    connection.execute_batch("PRAGMA user_version=2; INSERT INTO sessions(device,agent,id,cwd,started_at) VALUES('device-a','codex','session-a','/repo',1000);").unwrap();
    drop(connection);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    store
        .apply_project(&origin_project("device-a", "acme/today", 0), 2_000)
        .unwrap();
    origin_request(&mut store, &session(), 3_000);
    assert_eq!(store.ledger_record(&session()).unwrap().repository, None);
}

#[test]
fn a_v3_store_keeps_its_session_origins_when_the_backlog_arrives() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(super::super::SCHEMA).unwrap();
    connection.execute_batch(SCHEMA).unwrap();
    connection.execute_batch("INSERT INTO sessions(device,agent,id,cwd,started_at) VALUES('device-a','codex','session-a','/repo',1000);").unwrap();
    connection.execute_batch(ORIGIN_SCHEMA).unwrap();
    connection.execute_batch("PRAGMA user_version=3; UPDATE ledger_session_origins SET project='/repo',repository='acme/first';").unwrap();
    drop(connection);
    let (mut store, opened) = LinkStore::open(&path).unwrap();
    assert_eq!(opened, super::super::Opened::Existing);
    assert_eq!(
        store
            .connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        super::super::SCHEMA_VERSION
    );
    assert_eq!(
        store
            .ledger_record(&session())
            .unwrap()
            .repository
            .as_deref(),
        Some("acme/first")
    );
    assert!(store.ledger_call(LedgerCall::BacklogKeys).is_ok());
}

fn request(store: &mut LinkStore, offset: u64, text: &str) {
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: session(),
            cwd: "/repo".into(),
            path: None,
            requests: vec![RecordedRequest {
                offset,
                at_unix_ms: offset * 1_000,
                text: text.into(),
                author: WorkAuthor::Operator,
                ..RecordedRequest::default()
            }],
        })
        .unwrap();
}

fn history_request(
    store: &mut LinkStore,
    identity: &SessionIdentity,
    offset: u64,
    at: u64,
    text: &str,
    author: WorkAuthor,
) {
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: identity.clone(),
            cwd: "/repo".into(),
            path: None,
            requests: vec![RecordedRequest {
                offset,
                at_unix_ms: at,
                text: text.into(),
                author,
                ..RecordedRequest::default()
            }],
        })
        .unwrap();
}

#[test]
fn history_searches_retained_operator_excerpts_and_opt_in_titles_and_flow_names() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    history_request(
        &mut store,
        &session(),
        11,
        1_000,
        "내 needle 요청",
        WorkAuthor::Operator,
    );
    history_request(
        &mut store,
        &session(),
        12,
        2_000,
        "needle 부모 편지",
        WorkAuthor::Parent,
    );
    history_request(
        &mut store,
        &session(),
        13,
        3_000,
        "두 번째 needle 요청",
        WorkAuthor::Operator,
    );
    store
        .apply_ledger_update(&LedgerUpdate::Title {
            session: session(),
            native_title: Some("title-only".into()),
            manual_title: None,
            state: "working".into(),
            settled: true,
        })
        .unwrap();
    chapter(&mut store);
    let options = SessionSearchOptions::default();
    let page = store
        .ledger_search_page("needle", &options, true, &[])
        .unwrap();
    assert_eq!(page.results.len(), 1);
    let hit = &page.results[0];
    assert_eq!((hit.match_count, hit.request_count), (2, 2));
    assert_eq!(
        hit.matches
            .iter()
            .map(|m| m.request_offset)
            .collect::<Vec<_>>(),
        [Some(13), Some(11)]
    );
    assert!(
        hit.matches
            .iter()
            .all(|m| m.kind == SessionSearchKind::Request)
    );
    assert_eq!(
        hit.status,
        SessionSearchStatus::Retained,
        "a historical title state is not current activity"
    );
    assert!(
        hit.project_root.is_none(),
        "today's cwd cannot invent historical project ownership"
    );
    assert!(
        store
            .ledger_search_page("부모 편지", &options, true, &[])
            .unwrap()
            .results
            .is_empty()
    );
    assert!(
        store
            .ledger_search_page("title-only", &options, true, &[])
            .unwrap()
            .results
            .is_empty()
    );
    let extra = SessionSearchOptions {
        include_titles: true,
        include_flows: true,
        ..Default::default()
    };
    assert_eq!(
        store
            .ledger_search_page("title-only", &extra, true, &[])
            .unwrap()
            .results[0]
            .matches[0]
            .kind,
        SessionSearchKind::Title
    );
    assert_eq!(
        store
            .ledger_search_page("세션 작업 기록", &extra, true, &[])
            .unwrap()
            .results[0]
            .matches[0]
            .kind,
        SessionSearchKind::Flow
    );
    assert!(
        store
            .ledger_search_page("세션 작업 기록", &extra, false, &[])
            .unwrap()
            .results
            .is_empty()
    );
    let long = format!("{}not-retained", "가".repeat(500));
    history_request(
        &mut store,
        &session(),
        14,
        4_000,
        &long,
        WorkAuthor::Operator,
    );
    assert!(
        store
            .ledger_search_page("not-retained", &options, true, &[])
            .unwrap()
            .results
            .is_empty()
    );
    let blank = store.ledger_search_page("", &options, false, &[]).unwrap();
    assert_eq!(blank.results[0].matches[0].text.chars().count(), 500);
    assert_eq!(blank.results[0].matches[0].request_offset, Some(14));
}

#[test]
fn history_filters_device_original_project_agent_time_and_status_before_the_page_limit() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    store
        .apply_project(&origin_project("device-a", "owner/repo", 1), 500)
        .unwrap();
    let target = session();
    origin_native(&mut store, &target, "/repo", 1_000);
    history_request(
        &mut store,
        &target,
        71,
        1_200,
        "same query",
        WorkAuthor::Operator,
    );
    // More than a page of newer matches would hide this older session if
    // any filter were applied after a global limit or a global ranking.
    for n in 0..60 {
        let identity = SessionIdentity {
            device_id: "device-b".into(),
            agent: "claude".into(),
            session_id: format!("other-{n:02}"),
        };
        history_request(
            &mut store,
            &identity,
            1,
            5_000 + n,
            "same query",
            WorkAuthor::Operator,
        );
    }
    let presence = [SessionSearchPresence {
        session: target.clone(),
        status: SessionSearchStatus::Working,
    }];
    for options in [
        SessionSearchOptions {
            device_id: Some("device-a".into()),
            ..Default::default()
        },
        SessionSearchOptions {
            project_root: Some("/repo".into()),
            ..Default::default()
        },
        SessionSearchOptions {
            agent: Some("codex".into()),
            ..Default::default()
        },
        SessionSearchOptions {
            until_unix_ms: Some(2_000),
            ..Default::default()
        },
        SessionSearchOptions {
            status: Some(SessionSearchStatus::Working),
            ..Default::default()
        },
        SessionSearchOptions {
            status: Some(SessionSearchStatus::Current),
            ..Default::default()
        },
    ] {
        let hits = store
            .ledger_search_page("same query", &options, false, &presence)
            .unwrap();
        assert_eq!(hits.results.len(), 1, "{options:?}");
        assert_eq!(hits.results[0].session, target);
        assert_eq!(hits.results[0].project_root.as_deref(), Some("/repo"));
        assert!(hits.next_cursor.is_none());
    }
    let options = SessionSearchOptions {
        since_unix_ms: Some(1_300),
        until_unix_ms: Some(2_000),
        ..Default::default()
    };
    assert!(
        store
            .ledger_search_page("same query", &options, true, &presence)
            .unwrap()
            .results
            .is_empty()
    );
    let archived = [SessionSearchPresence {
        session: target.clone(),
        status: SessionSearchStatus::Archived,
    }];
    let options = SessionSearchOptions {
        status: Some(SessionSearchStatus::Archived),
        ..Default::default()
    };
    assert_eq!(
        store
            .ledger_search_page("", &options, false, &archived)
            .unwrap()
            .results[0]
            .session,
        target
    );
}

#[test]
fn history_tuple_cursor_pages_equal_times_and_reused_ids_without_duplicates_or_missing_sessions() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let mut expected = Vec::new();
    for n in 0..26 {
        for (device, agent) in [("a", "codex"), ("a", "claude"), ("b", "codex")] {
            let identity = SessionIdentity {
                device_id: device.into(),
                agent: agent.into(),
                session_id: format!("shared-{n:02}"),
            };
            history_request(
                &mut store,
                &identity,
                1,
                10_000,
                "literal %_\\ needle",
                WorkAuthor::Operator,
            );
            expected.push(identity);
        }
    }
    expected.sort();
    for query in ["", "%_\\"] {
        let first = store
            .ledger_search_page(query, &SessionSearchOptions::default(), false, &[])
            .unwrap();
        assert_eq!(first.results.len(), 50);
        let options = SessionSearchOptions {
            cursor: first.next_cursor.clone(),
            ..Default::default()
        };
        let second = store
            .ledger_search_page(query, &options, false, &[])
            .unwrap();
        assert_eq!(second.results.len(), 28);
        assert!(second.next_cursor.is_none());
        let identities = first
            .results
            .into_iter()
            .chain(second.results)
            .map(|hit| hit.session)
            .collect::<Vec<_>>();
        assert_eq!(identities, expected);
    }
}

#[test]
fn history_current_state_uses_the_native_readers_name_on_the_same_device_and_provider() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let identity = SessionIdentity {
        device_id: "device-a".into(),
        agent: "pi".into(),
        session_id: "native-id".into(),
    };
    history_request(
        &mut store,
        &identity,
        1,
        100,
        "find this request",
        WorkAuthor::Operator,
    );
    let path = "/fixture/pi.jsonl";
    store
        .connection
        .execute(
            "INSERT INTO cursors(device,path,agent,stamp,session) VALUES(?1,?2,?3,'witness',?4)",
            params![
                identity.device_id,
                path,
                identity.agent,
                identity.session_id
            ],
        )
        .unwrap();
    let presence = [
        SessionSearchPresence {
            session: SessionIdentity {
                session_id: path.into(),
                ..identity.clone()
            },
            status: SessionSearchStatus::Working,
        },
        SessionSearchPresence {
            session: identity.clone(),
            status: SessionSearchStatus::Archived,
        },
        SessionSearchPresence {
            session: SessionIdentity {
                device_id: "device-b".into(),
                session_id: path.into(),
                ..identity.clone()
            },
            status: SessionSearchStatus::NeedsYou,
        },
    ];
    let options = SessionSearchOptions {
        status: Some(SessionSearchStatus::Working),
        ..Default::default()
    };
    let found = store
        .ledger_search_page("find", &options, false, &presence)
        .unwrap();
    assert_eq!(found.results.len(), 1);
    assert_eq!(found.results[0].session, identity);
    assert_eq!(found.results[0].status, SessionSearchStatus::Working);
    let other = SessionSearchOptions {
        status: Some(SessionSearchStatus::NeedsYou),
        ..Default::default()
    };
    assert!(
        store
            .ledger_search_page("find", &other, false, &presence)
            .unwrap()
            .results
            .is_empty()
    );
}

fn chapter(store: &mut LinkStore) {
    store
        .apply_ledger_update(&LedgerUpdate::Chapter {
            session: session(),
            goal: "세션 작업 기록".into(),
            at_unix_ms: 1_000,
            change: FlowChange::New,
            closed_result: None,
        })
        .unwrap();
}

fn end(store: &mut LinkStore, offset: u64, judgment: TurnJudgment) {
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset,
            started_at_unix_ms: offset * 1_000 + 500,
            at_unix_ms: offset * 1_000 + 500,
            end: LabelEnd::Done,
            work_author: true,
            answers: vec![crate::links::ledger::AsksAnswer::plain(offset)],
            line: String::new(),
            turn_witness: None,
            judgment,
        })
        .unwrap();
}

#[test]
fn a_v1_store_keeps_its_sessions_and_links_through_migration() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(super::super::SCHEMA).unwrap();
    connection
        .execute_batch(
            "PRAGMA user_version=1; INSERT INTO sessions(device,agent,id,last_request) \
        VALUES('device-a','codex','session-a','legacy request');",
        )
        .unwrap();
    drop(connection);
    let (store, opened) = LinkStore::open(&path).unwrap();
    assert_eq!(opened, super::super::Opened::Existing);
    assert_eq!(
        store
            .connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        super::super::SCHEMA_VERSION
    );
    assert_eq!(
        store
            .connection
            .query_row("SELECT last_request FROM sessions", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "legacy request"
    );
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(requests(&record)[0].text, "legacy request");
    assert_eq!(
        store.ledger_search("legacy", false).unwrap()[0].session,
        session()
    );
    drop(store);
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .pragma_update(None, "user_version", super::super::SCHEMA_VERSION + 1)
        .unwrap();
    drop(connection);
    assert_eq!(LinkStore::open(&path).err().unwrap(), "links_store_newer");
}

/// The shape a build before session naming left (a read-only copy of an
/// installed `links.sqlite3`, 2026-10-14): Pi children recorded under their
/// files, one of them under a Pi parent's file, while the reader recorded
/// both sessions and their requests under the ids in their headers.
#[test]
fn edges_left_under_read_files_move_to_the_readers_names_once() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let device = "8f1c2d3e-4a5b-4c6d-8e7f-90a1b2c3d4e5";
    let lead = "/Users/example/.pi/agent/sessions/--work-app--/2026-10-10T04-36-40-242Z_01a1.jsonl";
    let fork = "/Users/example/.pi/agent/sessions/--work-app--/2026-10-10T05-23-34-783Z_01a2.jsonl";
    let unread =
        "/Users/example/.pi/agent/sessions/--work-app--/2026-10-10T06-00-00-000Z_01a3.jsonl";
    let (store, _) = LinkStore::open(&path).unwrap();
    store
        .connection
        .execute_batch(&format!(
            "DELETE FROM meta WHERE key='session_names';
             INSERT INTO sessions(device,agent,id,path,cwd,started_at) VALUES
              ('{device}','claude','claude-lead',NULL,'/work/app',1),
              ('{device}','pi','01a1','{lead}','/work/app',2),
              ('{device}','pi','01a2','{fork}','/work/app',3);
             INSERT INTO cursors(device,path,agent,stamp,session) VALUES
              ('{device}','{lead}','pi','s','01a1'),('{device}','{fork}','pi','s','01a2');
             INSERT INTO session_parents VALUES
              ('{device}','pi','{lead}','claude','claude-lead','bell-guard-lead','{device}'),
              ('{device}','pi','{fork}','pi','{lead}','re-pi','{device}'),
              ('{device}','pi','{unread}','claude','claude-lead','bell-guard-lead','{device}');
             INSERT INTO ledger_requests(device,agent,id,offset,at,text,author) VALUES
              ('{device}','pi','01a1',0,2,'brief from the lead','\"operator\"'),
              ('{device}','pi','01a2',0,3,'brief from re-pi','\"operator\"');"
        ))
        .unwrap();
    drop(store);

    let ((store, _), records) = crate::diagnostics::capture(|| LinkStore::open(&path).unwrap());
    let pi = |id: &str| SessionIdentity {
        device_id: device.into(),
        agent: "pi".into(),
        session_id: id.into(),
    };
    let lead_record = store
        .ledger_record(&SessionIdentity {
            device_id: device.into(),
            agent: "claude".into(),
            session_id: "claude-lead".into(),
        })
        .unwrap();
    assert_eq!(lead_record.children.len(), 1);
    assert_eq!(lead_record.children[0].session, pi("01a1"));
    assert_eq!(lead_record.children[0].children[0].session, pi("01a2"));
    for (id, parent) in [("01a1", "bell-guard-lead"), ("01a2", "re-pi")] {
        assert_eq!(
            requests(&store.ledger_record(&pi(id)).unwrap())[0].author,
            WorkAuthor::Parent
        );
        assert_eq!(
            store
                .ledger_context(&pi(id))
                .unwrap()
                .parent_name
                .as_deref(),
            Some(parent)
        );
    }
    // A file the reader never read keeps its edge for the read to name.
    assert_eq!(
        store
            .connection
            .query_row(
                "SELECT count(*) FROM session_parents WHERE id=?1",
                [unread],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    assert!(
        records.iter().any(|record| {
            record["kind"] == "store.session_names_moved" && record["files"] == 2
        })
    );
    drop(store);
    let (_, again) = crate::diagnostics::capture(|| LinkStore::open(&path).unwrap());
    assert!(
        !again
            .iter()
            .any(|record| record["kind"] == "store.session_names_moved")
    );
}

#[test]
fn questions_stay_requests_and_summary_off_search_excludes_judgments() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 화면을 만들어줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            ..Default::default()
        },
    );
    request(&mut store, 2, "어떻게 작동해?");
    end(&mut store, 2, TurnJudgment::default());
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.flows.len(), 1);
    assert_eq!(record.flows[0].request_count, 2);
    assert!(!store.ledger_search("세션 작업", true).unwrap().is_empty());
    assert!(store.ledger_search("세션 작업", false).unwrap().is_empty());
    assert_eq!(
        store.ledger_search("어떻게", false).unwrap()[0].matched,
        "어떻게 작동해?"
    );
    assert!(
        store.ledger_search("%", false).unwrap().is_empty(),
        "query text is not a wildcard"
    );
}

#[test]
fn an_untitled_ended_record_and_raw_search_keep_the_sessions_provider_title() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    request(&mut store, 1, "A raw request kept after the pane ends");
    assert_eq!(store.ledger_record(&session()).unwrap().title, "Codex");
    drop(store);
    let (store, _) = LinkStore::open(&path).unwrap();
    assert_eq!(store.ledger_record(&session()).unwrap().title, "Codex");
    assert_eq!(
        store.ledger_search("raw request", false).unwrap()[0].title,
        "Codex"
    );
}

#[test]
fn turn_replay_and_status_undo_survive_restart() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    request(&mut store, 1, "화면을 만들어줘");
    chapter(&mut store);
    let judgment = TurnJudgment {
        missed: vec![NewMissedWork {
            kind: MissedKind::Problem,
            text: "모바일 줄바꿈이 남음".into(),
            same_as: None,
            operator_only: None,
            to_parent: false,
            quote: None,
        }],
        ..Default::default()
    };
    end(&mut store, 1, judgment.clone());
    end(&mut store, 1, judgment);
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.missed.len(), 1);
    let id = record.missed[0].id.clone();
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id: id.clone(),
            status: MissedStatus::Dismissed,
        })
        .unwrap();
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    assert_eq!(
        store.ledger_record(&session()).unwrap().missed[0].status,
        MissedStatus::Dismissed
    );
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id,
            status: MissedStatus::Open,
        })
        .unwrap();
    assert_eq!(
        store.ledger_context(&session()).unwrap().open_missed.len(),
        1
    );
}

#[test]
fn record_fallbacks_use_the_sessions_title_for_every_supported_agent() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    for (agent, expected) in [
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("grok", "grok"),
        ("pi", "pi"),
        ("omp", "omp"),
        ("cursor", "cursor"),
    ] {
        let owner = SessionIdentity {
            agent: agent.into(),
            ..session()
        };
        store
            .apply_ledger_update(&LedgerUpdate::Requests {
                session: owner.clone(),
                cwd: "/repo".into(),
                path: None,
                requests: vec![RecordedRequest {
                    offset: 1,
                    at_unix_ms: 1_000,
                    text: "An untitled request".into(),
                    author: WorkAuthor::Operator,
                    ..RecordedRequest::default()
                }],
            })
            .unwrap();
        let record = store.ledger_record(&owner).unwrap();
        assert_eq!(record.title, expected);
        assert_eq!(record.fallback_title, expected);
    }
}

#[test]
fn request_retention_discards_the_oldest_and_keeps_recent_questions() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let batch = (1..=REQUEST_LIMIT as u64)
        .map(|offset| RecordedRequest {
            offset,
            at_unix_ms: offset * 1_000,
            text: format!("request {offset}"),
            author: WorkAuthor::Operator,
            ..RecordedRequest::default()
        })
        .collect();
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: session(),
            cwd: "/repo".into(),
            path: None,
            requests: batch,
        })
        .unwrap();
    request(&mut store, REQUEST_LIMIT as u64 + 1, "recent question");
    let record = store.ledger_record(&session()).unwrap();
    let kept = requests(&record);
    assert_eq!(kept.len(), REQUEST_LIMIT);
    assert_eq!(kept.last().unwrap().text, "recent question");
    assert!(kept.iter().all(|request| request.offset != 1));
    // The record says how many it no longer shows (B30).
    assert_eq!(record.omitted_requests, 1);
}

#[test]
fn an_off_or_failed_turn_remains_raw_after_restart_and_a_late_answer() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    request(&mut store, 1, "요약이 꺼진 동안 한 요청");
    chapter(&mut store);
    store
        .apply_ledger_update(&LedgerUpdate::Unjudged {
            session: session(),
            offsets: vec![1],
        })
        .unwrap();
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::Leftover,
                text: "과거 보고를 뒤늦게 등록하면 안 됨".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    let record = store.ledger_record(&session()).unwrap();
    assert!(record.missed.is_empty());
    assert!(record.status.is_none());
    assert_eq!(requests(&record)[0].text, "요약이 꺼진 동안 한 요청");
    assert_eq!(requests(&record)[0].summary, None);
}

#[test]
fn the_durable_issue_intent_keeps_the_original_attempt_and_closes_without_an_output() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    request(&mut store, 1, "구현해줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::Problem,
                text: "모바일 검증이 남음".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    let source = MissedSource {
        session: session(),
        id: store.ledger_record(&session()).unwrap().missed[0]
            .id
            .clone(),
    };
    let reserve = |title: &str, at| LedgerCall::ReserveIssue {
        key: AttemptKey::Missed(source.clone()),
        repository: "owner/repo".into(),
        title: title.into(),
        body: "본문".into(),
        at_unix_ms: at,
    };
    let LedgerAnswer::Attempt(first) = store.ledger_call(reserve("처음 제목", 2000)).unwrap()
    else {
        panic!("expected attempt")
    };
    assert!(!first.reconcile);
    assert!(store.ledger_record(&session()).unwrap().missed[0].creating);
    assert!(
        store
            .apply_ledger_update(&LedgerUpdate::MissedStatus {
                session: session(),
                id: source.id.clone(),
                status: MissedStatus::Dismissed
            })
            .is_err()
    );
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    store.recover_issue_attempts().unwrap();
    let LedgerAnswer::Attempt(retry) = store.ledger_call(reserve("수정한 제목", 4000)).unwrap()
    else {
        panic!("expected attempt")
    };
    assert!(retry.reconcile);
    assert_eq!(
        (retry.title.as_str(), retry.started_at_unix_ms),
        ("처음 제목", 2000)
    );
    store
        .ledger_call(LedgerCall::FinishIssue {
            key: AttemptKey::Missed(source.clone()),
            number: 7,
            url: "https://github.com/owner/repo/issues/7".into(),
        })
        .unwrap();
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.missed[0].status, MissedStatus::Backlog);
    assert_eq!(record.missed[0].issue_number, Some(7));
    assert_eq!(
        record.missed[0].backlog_key.as_deref(),
        Some("github:owner/repo#7")
    );
    assert!(
        record.outputs.is_empty(),
        "Hide-created issues attach to missed work, not session outputs (D-35)"
    );
    let LedgerAnswer::Attempt(completed) = store.ledger_call(reserve("다시 누름", 5000)).unwrap()
    else {
        panic!("expected attempt")
    };
    assert_eq!(completed.number, Some(7));
    assert!(
        store
            .ledger_call(LedgerCall::FinishIssue {
                key: AttemptKey::Missed(source),
                number: 8,
                url: "https://github.com/owner/repo/issues/8".into()
            })
            .is_err()
    );
}

#[test]
fn issue_creation_uses_both_window_edges_and_late_facts_attach_only_the_resolving_turn() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "처음 요청");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::FollowUp,
                text: "회귀 검증 이슈 등록".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    request(&mut store, 2, "등록해줘");
    let id = store.ledger_record(&session()).unwrap().missed[0]
        .id
        .clone();
    end(
        &mut store,
        2,
        TurnJudgment {
            resolved: vec![ResolvedMissedWork {
                id: id.clone(),
                issue_number: Some(1),
                reason: None,
            }],
            ..Default::default()
        },
    );
    assert_eq!(
        store.ledger_record(&session()).unwrap().missed[0].status,
        MissedStatus::Resolved
    );
    for (number, at, created) in [
        (1, 2300, 2300),
        (2, 8000, 10000),
        (3, 7999, 10000),
        (4, 40000, 10000),
        (5, 40001, 10000),
    ] {
        store.connection.execute("INSERT INTO ledger_sightings VALUES('device-a','codex','session-a','issue','owner/repo',?1,?2)",params![number,at]).unwrap();
        store.connection.execute("INSERT INTO ledger_output_facts VALUES('owner/repo','issue',?1,'Issue',?2,'open',?3,0,50000)",params![number,format!("https://github.com/owner/repo/issues/{number}"),created]).unwrap();
    }
    store.refresh_ledger_outputs().unwrap();
    let record = store.ledger_record(&session()).unwrap();
    let numbers = record
        .outputs
        .iter()
        .map(|output| output.number)
        .collect::<BTreeSet<_>>();
    assert_eq!(numbers, BTreeSet::from([1, 2, 4]));
    assert_eq!(record.missed[0].status, MissedStatus::Issue);
    assert_eq!(record.missed[0].issue_number, Some(1));
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id,
            status: MissedStatus::Open,
        })
        .unwrap_err();
}

/// An issue address a session printed reaches the project's issue read only
/// when it is in the project's repository: a test fixture's `acme/repo` is
/// never sent to GitHub, where it does not resolve.
#[test]
fn issue_sightings_outside_the_projects_repository_are_not_read() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "이슈 정리");
    for (repo, number) in [("owner/repo", 1), ("acme/repo", 2)] {
        store.connection.execute("INSERT INTO ledger_sightings VALUES('device-a','codex','session-a','issue',?1,?2,1000)",params![repo,number]).unwrap();
    }
    let mut project = crate::links::ProjectFacts {
        key: "project-a".into(),
        device_id: "device-a".into(),
        workspace_id: "workspace-a".into(),
        root: "/repo".into(),
        repository: None,
        repository_id: None,
        connection_epoch: 0,
        worktrees: Vec::new(),
        prs: Vec::new(),
        prs_read: true,
        outputs: Vec::new(),
    };
    store.apply_project(&project, 1).unwrap();
    assert_eq!(
        store.ledger_issue_refs("project-a").unwrap(),
        [],
        "no repository answered yet"
    );
    let own = crate::issues::IssueReference::parse("owner/repo#1", None).unwrap();
    project.repository = Some("owner/repo".into());
    project.repository_id = Some("R_1".into());
    store.apply_project(&project, 2).unwrap();
    assert_eq!(
        store.ledger_issue_refs("project-a").unwrap(),
        std::slice::from_ref(&own)
    );
    // A renamed repository keeps the sightings made under its old name.
    project.repository = Some("owner/renamed".into());
    store.apply_project(&project, 3).unwrap();
    assert_eq!(store.ledger_issue_refs("project-a").unwrap(), [own]);
}

#[test]
fn search_returns_one_session_with_its_latest_matching_request_and_own_title_when_off() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 첫 요청");
    request(&mut store, 2, "기록 마지막 요청");
    chapter(&mut store);
    store
        .apply_ledger_update(&LedgerUpdate::Title {
            session: session(),
            native_title: Some("세션 자기 제목".into()),
            manual_title: None,
            state: "seen".into(),
            settled: true,
        })
        .unwrap();
    let on = store.ledger_search("기록", true).unwrap();
    assert_eq!(on.len(), 1);
    assert_eq!(on[0].matched, "기록 마지막 요청");
    let off = store.ledger_search("기록", false).unwrap();
    assert_eq!(off.len(), 1);
    assert_eq!(off[0].title, "세션 자기 제목");
    assert_eq!(off[0].matched, "기록 마지막 요청");
}

#[test]
fn a_mixed_device_tree_groups_descendant_prs_under_the_direct_child() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "위임해 기록 화면 구현");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            ..Default::default()
        },
    );
    let child = SessionIdentity {
        device_id: "device-b".into(),
        agent: "claude".into(),
        session_id: "child".into(),
    };
    let grandchild = SessionIdentity {
        device_id: "device-a".into(),
        agent: "pi".into(),
        session_id: "grandchild".into(),
    };
    for (session, parent, at) in [
        (&child, session(), 1_100),
        (&grandchild, child.clone(), 1_200),
    ] {
        store
            .apply_ledger_update(&LedgerUpdate::Requests {
                session: session.clone(),
                cwd: "/repo".into(),
                path: None,
                requests: vec![RecordedRequest {
                    offset: 1,
                    at_unix_ms: at,
                    text: "부모가 준 일".into(),
                    author: WorkAuthor::Parent,
                    ..RecordedRequest::default()
                }],
            })
            .unwrap();
        store
            .connection
            .execute(
                "UPDATE sessions SET started_at=?4 WHERE device=?1 AND agent=?2 AND id=?3",
                params![session.device_id, session.agent, session.session_id, at],
            )
            .unwrap();
        store
            .apply_parents(&[crate::links::ParentFact {
                device_id: session.device_id.clone(),
                agent: session.agent.clone(),
                session_id: session.session_id.clone(),
                parent_device_id: parent.device_id,
                parent_agent: parent.agent,
                parent_session_id: parent.session_id,
                parent_name: "parent".into(),
            }])
            .unwrap();
        store
            .apply_ledger_update(&LedgerUpdate::Chapter {
                session: session.clone(),
                goal: "구현".into(),
                at_unix_ms: at,
                change: FlowChange::New,
                closed_result: None,
            })
            .unwrap();
        store
            .apply_ledger_update(&LedgerUpdate::TurnEnd {
                session: session.clone(),
                offset: 1,
                started_at_unix_ms: 1_400,
                at_unix_ms: 1_400,
                end: LabelEnd::Done,
                work_author: true,
                answers: vec![crate::links::ledger::AsksAnswer::plain(1)],
                line: String::new(),
                turn_witness: None,
                judgment: TurnJudgment {
                    missed: vec![NewMissedWork {
                        kind: MissedKind::Leftover,
                        text: "정리할 일".into(),
                        same_as: None,
                        operator_only: None,
                        to_parent: false,
                        quote: None,
                    }],
                    ..Default::default()
                },
            })
            .unwrap();
    }
    store.connection.execute("INSERT INTO ledger_outputs VALUES('device-a','pi','grandchild','pr','acme/app',12,'child PR','https://github.com/acme/app/pull/12','open',1200,1200)", []).unwrap();
    for state in ["open", "ci_failed", "closed", "merged"] {
        store
            .connection
            .execute("UPDATE ledger_outputs SET state=?1", [state])
            .unwrap();
        let record = store.ledger_record(&session()).unwrap();
        assert_eq!(record.children[0].session, child);
        assert_eq!(record.children[0].children[0].session, grandchild);
        assert_eq!(record.outputs.len(), 1);
        assert_eq!(record.outputs[0].source, grandchild);
        assert_eq!(record.outputs[0].state, state);
        assert_eq!(record.status.as_ref().map(|s| s.end), Some(LabelEnd::Done));
    }
    assert_eq!(
        store.ledger_context(&child).unwrap().parent_name.as_deref(),
        Some("parent")
    );
}

#[test]
fn delegated_raw_records_count_only_the_brief_and_parents_work_requests_and_keep_letters_dim() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "initial parent prompt");
    request(&mut store, 2, "operator direct input");
    store
        .apply_parents(&[crate::links::ParentFact {
            device_id: session().device_id,
            agent: session().agent,
            session_id: session().session_id,
            parent_device_id: "device-b".into(),
            parent_agent: "claude".into(),
            parent_session_id: "parent".into(),
            parent_name: "lead".into(),
        }])
        .unwrap();
    let facts = hide_session::links::LinkFacts {
        requests: vec![
            hide_session::links::RequestMark {
                offset: 3,
                at_unix_ms: 3_000,
                text: "parent work request".into(),
                sender: Some("lead".into()),
                letter_kind: Some("request".into()),
            },
            hide_session::links::RequestMark {
                offset: 4,
                at_unix_ms: 4_000,
                text: "other request".into(),
                sender: Some("peer".into()),
                letter_kind: Some("request".into()),
            },
            hide_session::links::RequestMark {
                offset: 5,
                at_unix_ms: 5_000,
                text: "parent report".into(),
                sender: Some("lead".into()),
                letter_kind: Some("report".into()),
            },
            hide_session::links::RequestMark {
                offset: 6,
                at_unix_ms: 6_000,
                text: "operator later input".into(),
                sender: None,
                letter_kind: None,
            },
        ],
        ..Default::default()
    };
    let tx = store.connection.transaction().unwrap();
    apply_reader(&tx, "device-a", "codex", "session-a", &facts).unwrap();
    tx.commit().unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        requests(&record)
            .iter()
            .map(|r| (r.text.as_str(), r.letter_from.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("initial parent prompt", None),
            ("parent work request", None),
            ("other request", Some("peer")),
            ("parent report", Some("lead")),
        ]
    );
    assert!(
        requests(&record)
            .iter()
            .all(|r| r.author == WorkAuthor::Parent)
    );
    // Letters stay visible but are not counted as requests (B24).
    assert_eq!(record.flows[0].request_count, 2);
}

#[test]
fn late_parent_retracts_judgments_and_refuses_in_flight_operator_work() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "initial parent prompt");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::Problem,
                text: "parent follow-up".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    request(&mut store, 2, "operator continuation");
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset: 2,
            started_at_unix_ms: 2500,
            at_unix_ms: 2500,
            end: LabelEnd::Blocked,
            work_author: true,
            answers: vec![crate::links::ledger::AsksAnswer::plain(2)],
            line: String::new(),
            turn_witness: None,
            judgment: TurnJudgment {
                resolved: vec![ResolvedMissedWork {
                    id: "missed-1-0".into(),
                    issue_number: None,
                    reason: None,
                }],
                ..Default::default()
            },
        })
        .unwrap();
    request(&mut store, 3, "operator new work");
    store.connection.execute("INSERT INTO ledger_outputs VALUES('device-a','codex','session-a','pr','owner/repo',7,'invalid continuation PR','https://github.com/owner/repo/pull/7','open',2200,2200)", []).unwrap();
    end(
        &mut store,
        3,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::Problem,
                text: "invalid follow-up".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    store
        .apply_parents(&[crate::links::ParentFact {
            device_id: session().device_id,
            agent: session().agent,
            session_id: session().session_id,
            parent_device_id: "device-b".into(),
            parent_agent: "claude".into(),
            parent_session_id: "parent".into(),
            parent_name: "lead".into(),
        }])
        .unwrap();
    // An END and a raw request captured before lineage arrived settle later.
    request(&mut store, 3, "stale captured operator request");
    end(
        &mut store,
        3,
        TurnJudgment {
            ..Default::default()
        },
    );
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(requests(&record).len(), 1);
    assert_eq!(record.status.as_ref().map(|s| s.end), Some(LabelEnd::Done));
    assert_eq!(record.missed.len(), 1);
    assert_eq!(record.missed[0].status, MissedStatus::Open);
    // A root-context verdict queued before the parent must not blacklist
    // a canonical request discovered after the cache recovers.
    store
        .apply_ledger_update(&LedgerUpdate::ExcludeRequests {
            session: session(),
            parent_name: None,
            offsets: vec![4],
        })
        .unwrap();
    let facts = hide_session::links::LinkFacts {
        requests: vec![hide_session::links::RequestMark {
            offset: 4,
            at_unix_ms: 4000,
            text: "real parent request".into(),
            sender: Some("lead".into()),
            letter_kind: Some("request".into()),
        }],
        ..Default::default()
    };
    let tx = store.connection.transaction().unwrap();
    apply_reader(&tx, "device-a", "codex", "session-a", &facts).unwrap();
    tx.commit().unwrap();
    assert_eq!(
        requests(&store.ledger_record(&session()).unwrap())
            .last()
            .unwrap()
            .text,
        "real parent request"
    );
}

#[test]
fn nested_repository_ownership_uses_the_deepest_path_on_the_sessions_device() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    // B13: establish the connection before the native work starts, rather
    // than assigning today's catalog to an already existing historical row.
    for (key, device, root, repo) in [
        ("a-outer", "device-a", "/repo", "owner/outer"),
        ("b-inner", "device-a", "/repo/tool", "owner/inner"),
        ("c-other", "device-b", "/repo/tool/task", "owner/other"),
    ] {
        store
            .apply_project(
                &crate::links::ProjectFacts {
                    key: key.into(),
                    device_id: device.into(),
                    root: root.into(),
                    repository: Some(repo.into()),
                    ..Default::default()
                },
                500,
            )
            .unwrap();
    }
    origin_native(&mut store, &session(), "/repo/tool/task", 1_000);
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: session(),
            cwd: "/repo/tool/task".into(),
            path: None,
            requests: vec![RecordedRequest {
                offset: 1,
                at_unix_ms: 1_000,
                text: "inner work".into(),
                author: WorkAuthor::Operator,
                ..RecordedRequest::default()
            }],
        })
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.project.as_deref(), Some("/repo/tool"));
    assert_eq!(record.repository.as_deref(), Some("owner/inner"));
    // The inner task worktree has disappeared; its learned path still
    // belongs to the inner repository for surviving-checkout fallback.
    store
        .connection
        .execute("UPDATE sessions SET cwd='/elsewhere/old-task'", [])
        .unwrap();
    store
        .connection
        .execute(
            "INSERT INTO worktrees VALUES('b-inner','/elsewhere/old-task','task',1000,2000)",
            [],
        )
        .unwrap();
    assert_eq!(
        store
            .ledger_record(&session())
            .unwrap()
            .repository
            .as_deref(),
        Some("owner/inner")
    );
}

/// The record keeps every worktree a project has had after its folder is
/// gone, so a machine that makes a worktree per task holds hundreds; a new
/// session in one of them is still recorded under its project.
#[test]
fn a_new_session_is_recorded_however_many_worktrees_its_project_has_had() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let mut project = origin_project("device-a", "acme/original", 0);
    project.worktrees = (0..600)
        .map(|task| crate::links::WorktreeFact {
            path: format!("/repo.worktrees/task-{task}"),
            branch: Some(format!("task-{task}")),
            created_at_unix_ms: None,
        })
        .collect();
    store.apply_project(&project, 1_000).unwrap();
    origin_native(&mut store, &session(), "/repo.worktrees/task-7/web", 2_000);
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.project.as_deref(), Some("/repo"));
    assert_eq!(record.repository.as_deref(), Some("acme/original"));
}

/// `백로그로` on a Local project marks the line with the memo it made, the
/// memo's origin reads the line back, and `되돌리기` opens the line again.
#[test]
fn a_memo_from_missed_work_marks_its_line_and_undo_opens_it_again() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "구현해줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::FollowUp,
                text: "문서 갱신".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    let source = MissedSource {
        session: session(),
        id: store.ledger_record(&session()).unwrap().missed[0]
            .id
            .clone(),
    };
    let key = "local:/repo#3".to_owned();
    store
        .ledger_call(LedgerCall::BacklogLocal {
            source: source.clone(),
            backlog_key: key.clone(),
        })
        .unwrap();
    let missed = &store.ledger_record(&session()).unwrap().missed[0];
    assert_eq!(missed.status, MissedStatus::Backlog);
    assert_eq!(missed.backlog_key.as_deref(), Some(key.as_str()));
    let LedgerAnswer::BacklogKeys { missed: keys, .. } =
        store.ledger_call(LedgerCall::BacklogKeys).unwrap()
    else {
        panic!("expected the missed lines' items")
    };
    assert_eq!(
        keys,
        [BacklogMissedKey {
            task_key: key.clone(),
            device_id: Some(session().device_id)
        }],
        "the backlog row's flag names the memo"
    );
    assert!(
        store
            .ledger_call(LedgerCall::BacklogLocal {
                source,
                backlog_key: "local:/repo#4".into(),
            })
            .is_err(),
        "a line already in the backlog makes no second item"
    );
    let LedgerAnswer::Origin(Some(origin)) = store
        .ledger_call(LedgerCall::BacklogOrigin {
            target: BacklogTarget::for_project(&session().device_id, "/repo", &key).unwrap(),
        })
        .unwrap()
    else {
        panic!("expected the memo's origin")
    };
    assert_eq!(origin.session, session());
    assert_eq!(origin.missed.text, "문서 갱신");

    store
        .ledger_call(LedgerCall::ReleaseBacklog {
            target: BacklogTarget::for_project(&session().device_id, "/repo", &key).unwrap(),
        })
        .unwrap();
    let missed = &store.ledger_record(&session()).unwrap().missed[0];
    assert_eq!(missed.status, MissedStatus::Open);
    assert_eq!(missed.backlog_key, None);
    let LedgerAnswer::BacklogKeys { missed: keys, .. } =
        store.ledger_call(LedgerCall::BacklogKeys).unwrap()
    else {
        panic!("expected the missed lines' items")
    };
    assert!(keys.is_empty(), "an undone item is no longer flagged");
}

/// A typed item whose create was not confirmed is offered after a restart;
/// a confirmed or put-away one is not.
#[test]
fn only_unconfirmed_typed_items_are_pending_after_a_restart() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let intent = |name: &str| BacklogIntent {
        intent: name.into(),
        device: "mac".into(),
        project: "/repo".into(),
        workspace_id: "w".into(),
    };
    for (name, at) in [("made", 1), ("lost", 2), ("dropped", 3)] {
        store
            .ledger_call(LedgerCall::ReserveIssue {
                key: AttemptKey::Intent(intent(name)),
                repository: "owner/repo".into(),
                title: format!("{name} item"),
                body: String::new(),
                at_unix_ms: at,
            })
            .unwrap();
    }
    store
        .ledger_call(LedgerCall::FinishIssue {
            key: AttemptKey::Intent(intent("made")),
            number: 5,
            url: "https://github.com/owner/repo/issues/5".into(),
        })
        .unwrap();
    store
        .ledger_call(LedgerCall::UnknownIssue(AttemptKey::Intent(intent("lost"))))
        .unwrap();
    store
        .ledger_call(LedgerCall::DismissBacklog {
            intent: "dropped".into(),
        })
        .unwrap();
    let LedgerAnswer::Pending(rows) = store.ledger_call(LedgerCall::PendingBacklog).unwrap() else {
        panic!("expected pending rows")
    };
    assert_eq!(
        rows.iter()
            .map(|row| (row.intent.intent.as_str(), row.title.as_str()))
            .collect::<Vec<_>>(),
        [("lost", "lost item")]
    );
}

/// `되돌리기` closes only an issue a completed create names, across a
/// restart; once undone, the create names it no more (D-21).
#[test]
fn only_an_issue_hide_made_is_named_as_made_after_a_restart_until_it_is_undone() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let intent = |name: &str| BacklogIntent {
        intent: name.into(),
        device: "mac".into(),
        project: "/repo".into(),
        workspace_id: "w".into(),
    };
    {
        let (mut store, _) = LinkStore::open(&path).unwrap();
        for name in ["made", "lost"] {
            store
                .ledger_call(LedgerCall::ReserveIssue {
                    key: AttemptKey::Intent(intent(name)),
                    repository: "owner/repo".into(),
                    title: format!("{name} item"),
                    body: String::new(),
                    at_unix_ms: 1,
                })
                .unwrap();
        }
        store
            .ledger_call(LedgerCall::FinishIssue {
                key: AttemptKey::Intent(intent("made")),
                number: 5,
                url: "https://github.com/owner/repo/issues/5".into(),
            })
            .unwrap();
    }
    let (mut store, _) = LinkStore::open(&path).unwrap();
    let made = |store: &mut LinkStore, repository: &str, number: u32| {
        matches!(
            store
                .ledger_call(LedgerCall::MadeIssue {
                    repository: repository.into(),
                    number,
                })
                .unwrap(),
            LedgerAnswer::Made(true)
        )
    };
    assert!(made(&mut store, "Owner/Repo", 5));
    assert!(
        !made(&mut store, "owner/repo", 6),
        "an issue Hide never made"
    );
    assert!(
        !made(&mut store, "other/repo", 5),
        "the same number elsewhere"
    );
    let LedgerAnswer::BacklogKeys { made: keys, .. } =
        store.ledger_call(LedgerCall::BacklogKeys).unwrap()
    else {
        panic!("expected the backlog keys")
    };
    assert_eq!(keys, ["github:owner/repo#5"]);

    store
        .ledger_call(LedgerCall::ReleaseBacklog {
            target: BacklogTarget::for_project("device-a", "/repo", "github:owner/repo#5").unwrap(),
        })
        .unwrap();
    assert!(
        !made(&mut store, "owner/repo", 5),
        "an undone issue is closed"
    );
}

/// Undone typed items leave the ledger like confirmed ones, so a device
/// that undid many items can still add one (engineering principle 15).
#[test]
fn undone_typed_items_are_pruned_and_never_fill_the_backlog_ledger() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let intent = |index: usize| BacklogIntent {
        intent: format!("i-{index}"),
        device: "mac".into(),
        project: "/repo".into(),
        workspace_id: "w".into(),
    };
    for index in 0..=BACKLOG_INTENT_LIMIT {
        store
            .ledger_call(LedgerCall::ReserveIssue {
                key: AttemptKey::Intent(intent(index)),
                repository: "owner/repo".into(),
                title: format!("item {index}"),
                body: String::new(),
                at_unix_ms: index as u64,
            })
            .unwrap_or_else(|code| panic!("item {index} refused: {code}"));
        let number = index as u64 + 1;
        store
            .ledger_call(LedgerCall::FinishIssue {
                key: AttemptKey::Intent(intent(index)),
                number,
                url: format!("https://github.com/owner/repo/issues/{number}"),
            })
            .unwrap();
        store
            .ledger_call(LedgerCall::ReleaseBacklog {
                target: BacklogTarget::for_project(
                    "device-a",
                    "/repo",
                    &format!("github:owner/repo#{number}"),
                )
                .unwrap(),
            })
            .unwrap();
    }
}

/// Unconfirmed typed items are never evicted: past what a restart offers
/// back a new create is refused, and putting one away lets the next in.
#[test]
fn unconfirmed_typed_items_are_kept_and_a_create_past_them_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let intent = |index: usize| BacklogIntent {
        intent: format!("i-{index:02}"),
        device: "mac".into(),
        project: "/repo".into(),
        workspace_id: "w".into(),
    };
    let reserve = |store: &mut LinkStore, index: usize| {
        store.ledger_call(LedgerCall::ReserveIssue {
            key: AttemptKey::Intent(intent(index)),
            repository: "owner/repo".into(),
            title: format!("item {index}"),
            body: String::new(),
            at_unix_ms: index as u64,
        })
    };
    for index in 0..PENDING_BACKLOG_LIMIT {
        reserve(&mut store, index).unwrap();
        store
            .ledger_call(LedgerCall::UnknownIssue(AttemptKey::Intent(intent(index))))
            .unwrap();
    }
    assert_eq!(
        reserve(&mut store, PENDING_BACKLOG_LIMIT).unwrap_err(),
        "ledger_backlog_pending_capacity"
    );
    let LedgerAnswer::Pending(rows) = store.ledger_call(LedgerCall::PendingBacklog).unwrap() else {
        panic!("expected pending rows")
    };
    assert_eq!(
        rows.len(),
        PENDING_BACKLOG_LIMIT,
        "every one is still offered"
    );
    assert!(
        matches!(reserve(&mut store, 0).unwrap(), LedgerAnswer::Attempt(attempt) if attempt.reconcile),
        "the oldest one's retry still looks for what it made"
    );
    store
        .ledger_call(LedgerCall::DismissBacklog {
            intent: "i-00".into(),
        })
        .unwrap();
    assert!(reserve(&mut store, PENDING_BACKLOG_LIMIT).is_ok());
}

/// D-21: version 7 drops the task checklist with no way back, keeps every
/// request, chapter and turn, and owes no summary for a request recorded
/// before it.
#[test]
fn a_version_6_record_opens_without_its_tasks_and_owes_no_old_summaries() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (store, _) = LinkStore::open(&path).unwrap();
    store
        .connection
        .execute_batch(super::UNDO_CLOSED_FLOW_SCHEMA)
        .unwrap();
    store
        .connection
        .execute_batch(super::UNDO_FLOW_SCHEMA)
        .unwrap();
    store
        .connection
        .execute_batch(
            "PRAGMA user_version=6;
             INSERT INTO sessions(device,agent,id,cwd,started_at) VALUES('device-a','codex','session-a','/repo',1000);
             INSERT INTO ledger_requests(device,agent,id,offset,at,text,author,chapter,task_ids,judged)
               VALUES('device-a','codex','session-a',1,1000,'old request','\"operator\"','chapter-1000','[\"task-1\"]',1);
             INSERT INTO ledger_chapters VALUES('device-a','codex','session-a','chapter-1000','old goal',1000);
             INSERT INTO ledger_tasks VALUES('device-a','codex','session-a','task-1','chapter-1000','old task',1000,1500,'\"done\"');
             INSERT INTO ledger_turns(device,agent,id,offset,start_at,end_at,end,task_ids,output_task)
               VALUES('device-a','codex','session-a',1,1000,1500,'\"done\"','[\"task-1\"]','task-1');",
        )
        .unwrap();
    drop(store);
    let (store, _) = LinkStore::open(&path).unwrap();
    let tables: i64 = store
        .connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name='ledger_tasks'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.title, "old goal");
    assert_eq!(record.flows.len(), 1);
    assert_eq!(record.flows[0].name, "old goal");
    assert_eq!(requests(&record)[0].text, "old request");
    assert_eq!(requests(&record)[0].summary, None);
    assert_eq!(record.status.as_ref().map(|s| s.end), Some(LabelEnd::Done));
    assert!(store.ledger_context(&session()).unwrap().owed.is_empty());
}

fn flow(store: &mut LinkStore, goal: &str, at_unix_ms: u64, change: FlowChange) {
    store
        .apply_ledger_update(&LedgerUpdate::Chapter {
            session: session(),
            goal: goal.into(),
            at_unix_ms,
            change,
            closed_result: None,
        })
        .unwrap();
}

fn turn(store: &mut LinkStore, offset: u64, end: LabelEnd, line: &str) {
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset,
            started_at_unix_ms: offset * 1_000 + 500,
            at_unix_ms: offset * 1_000 + 500,
            end,
            work_author: true,
            answers: vec![crate::links::ledger::AsksAnswer::plain(offset)],
            line: line.into(),
            turn_witness: None,
            judgment: TurnJudgment::default(),
        })
        .unwrap();
}

fn recorded(store: &mut LinkStore, requests: Vec<RecordedRequest>) {
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: session(),
            cwd: "/repo".into(),
            path: None,
            requests,
        })
        .unwrap();
}

/// D-03, D-05, D-09, D-11: a request belongs to the flow open when it was
/// sent; a new deliverable opens a flow, a clearer name renames the open
/// one, and a past flow shows how its turns ended.
#[test]
fn requests_fall_into_the_flow_open_when_sent_and_a_past_flow_keeps_its_result() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 화면 시안 만들어줘");
    flow(&mut store, "기록 화면 시안", 1_000, FlowChange::New);
    turn(&mut store, 1, LabelEnd::Done, "시안 두 장 완성");
    request(&mut store, 2, "이걸로 PRD 써줘");
    flow(&mut store, "기록 PRD", 2_000, FlowChange::New);
    request(&mut store, 3, "결정 표도 넣어줘");
    flow(&mut store, "기록 화면 PRD 작성", 3_000, FlowChange::Rename);
    turn(&mut store, 3, LabelEnd::Working, "PRD 쓰는 중");
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        record
            .flows
            .iter()
            .map(|flow| {
                (
                    flow.name.as_str(),
                    flow.requests.iter().map(|r| r.offset).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
        [
            ("기록 화면 시안", vec![1]),
            ("기록 화면 PRD 작성", vec![2, 3])
        ]
    );
    let Some(FlowResult::Turn(result)) = record.flows[0].result.as_ref() else {
        panic!("a past flow's result is its finished turn");
    };
    assert_eq!(
        (result.end, result.line.as_str()),
        (LabelEnd::Done, "시안 두 장 완성")
    );
    assert_eq!(record.title, "기록 화면 PRD 작성");
    // The same goal again opens nothing.
    flow(&mut store, "기록 화면 PRD 작성", 4_000, FlowChange::New);
    assert_eq!(store.ledger_record(&session()).unwrap().flows.len(), 2);
}

/// D-10, B8-B10: a usage-limit turn is skipped for the top state and shown
/// as a badge; a session whose every turn hit the limit reads blocked.
#[test]
fn a_limited_turn_leaves_the_last_real_state_on_top_with_a_badge() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "검수 리포트 정리해줘");
    chapter(&mut store);
    turn(&mut store, 1, LabelEnd::Limited, "사용 한도 도달");
    let status = store.ledger_record(&session()).unwrap().status.unwrap();
    assert_eq!(status.end, LabelEnd::Blocked);
    assert_eq!(status.limited.as_deref(), Some("사용 한도 도달"));
    request(&mut store, 2, "계속");
    turn(&mut store, 2, LabelEnd::Question, "1번과 2번 중 고르기");
    request(&mut store, 3, "1번");
    turn(&mut store, 3, LabelEnd::Limited, "주간 한도 도달");
    let record = store.ledger_record(&session()).unwrap();
    let status = record.status.unwrap();
    assert_eq!(
        (status.end, status.line.as_str(), status.limited.as_deref()),
        (
            LabelEnd::Question,
            "1번과 2번 중 고르기",
            Some("주간 한도 도달")
        )
    );
    // The flow's result skips the limit too.
    assert!(matches!(
        record.flows[0].result.as_ref(),
        Some(FlowResult::Turn(TurnOutcome {
            end: LabelEnd::Question,
            ..
        }))
    ));
    // Once a real turn follows, the badge goes.
    request(&mut store, 4, "다시");
    turn(&mut store, 4, LabelEnd::Done, "끝");
    let status = store.ledger_record(&session()).unwrap().status.unwrap();
    assert_eq!((status.end, status.limited), (LabelEnd::Done, None));
}

/// D-18, B24-B26: a request repeated within a minute is one line with a
/// count, a letter is a dim line that is not counted, an attachment path
/// becomes an image count, and `/goal` is marked rather than shown.
#[test]
fn the_request_list_merges_repeats_counts_images_marks_goals_and_keeps_letters_dim() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let operator = |offset: u64, at: u64, text: &str| RecordedRequest {
        offset,
        at_unix_ms: at,
        text: text.into(),
        author: WorkAuthor::Operator,
        ..RecordedRequest::default()
    };
    recorded(
        &mut store,
        vec![
            operator(1, 1_000, "/goal 출시 전 검수"),
            operator(2, 10_000, "다시 돌려줘"),
            operator(3, 17_000, "다시 돌려줘"),
            operator(4, 200_000, "다시 돌려줘"),
            operator(5, 210_000, "'/tmp/shot.png' 이 화면 봐줘"),
            RecordedRequest {
                letter_from: Some("ci-lead".into()),
                ..operator(6, 220_000, "🦉 letter from ci-lead")
            },
        ],
    );
    chapter(&mut store);
    let record = store.ledger_record(&session()).unwrap();
    let lines = requests(&record)
        .into_iter()
        .map(|r| (r.text, r.count, r.images, r.goal_command, r.letter_from))
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            ("출시 전 검수".to_owned(), 1, 0, true, None),
            ("다시 돌려줘".to_owned(), 2, 0, false, None),
            ("다시 돌려줘".to_owned(), 1, 0, false, None),
            ("이 화면 봐줘".to_owned(), 1, 1, false, None),
            (
                "🦉 letter from ci-lead".to_owned(),
                1,
                0,
                false,
                Some("ci-lead".to_owned())
            ),
        ]
    );
    // A repeat is the same request sent twice, and a letter is none.
    assert_eq!(record.flows[0].request_count, 4);
}

/// D-06, B12: a summary lands on its request, and only requests recorded
/// after summaries came on, with none yet, are owed one.
#[test]
fn a_summary_lands_on_its_request_and_only_newer_unsummarized_requests_are_owed() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let now = crate::links::now_ms();
    let operator = |offset: u64, at: u64, text: &str| RecordedRequest {
        offset,
        at_unix_ms: at,
        text: text.into(),
        author: WorkAuthor::Operator,
        ..RecordedRequest::default()
    };
    recorded(
        &mut store,
        vec![
            operator(1, 1_000, "예전 요청"),
            operator(2, now, "1번으로 해줘"),
            operator(3, now + 1, "왜 막혔어?"),
            RecordedRequest {
                letter_from: Some("ci-lead".into()),
                ..operator(4, now + 2, "🦉 letter from ci-lead")
            },
        ],
    );
    let owed = |store: &LinkStore| {
        store
            .ledger_context(&session())
            .unwrap()
            .owed
            .into_iter()
            .map(|request| request.offset)
            .collect::<Vec<_>>()
    };
    assert_eq!(owed(&store), [2, 3]);
    assert_eq!(
        store.ledger_context(&session()).unwrap().newest_offset,
        Some(4)
    );
    store
        .apply_ledger_update(&LedgerUpdate::Summaries {
            session: session(),
            summaries: vec![RequestSummary {
                offset: 2,
                summary: "1번 방식(흐름 묶기)으로 진행".into(),
                answers: Some("무엇으로 묶을지".into()),
            }],
        })
        .unwrap();
    assert_eq!(owed(&store), [3]);
    let shown = requests(&store.ledger_record(&session()).unwrap());
    let answered = shown.iter().find(|request| request.offset == 2).unwrap();
    assert_eq!(
        answered.summary.as_deref(),
        Some("1번 방식(흐름 묶기)으로 진행")
    );
    assert_eq!(answered.answers.as_deref(), Some("무엇으로 묶을지"));
    for invalid in ["  ", &"가".repeat(SUMMARY_CHARS + 1)] {
        assert_eq!(
            store
                .apply_ledger_update(&LedgerUpdate::Summaries {
                    session: session(),
                    summaries: vec![RequestSummary {
                        offset: 3,
                        summary: invalid.to_owned(),
                        answers: None,
                    }],
                })
                .unwrap_err(),
            "ledger_summary_invalid"
        );
    }
}

/// D-14, B21: a pull request the label judged this session made is its
/// output even when the link reader's sighting window missed it.
#[test]
fn a_pull_request_the_label_judged_made_here_is_an_output_outside_the_reader_window() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "PR 올려줘");
    chapter(&mut store);
    store
        .connection
        .execute_batch(
            "INSERT INTO repo_names VALUES('acme/app','id:1');
             INSERT INTO prs VALUES('id:1',41,'project:app','feat/x','Record flows','https://github.com/acme/app/pull/41',100000000,NULL,NULL,1);
             INSERT INTO ledger_sightings VALUES('device-a','codex','session-a','pr','acme/app',41,900000000);",
        )
        .unwrap();
    store.refresh_ledger_outputs().unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.outputs.len(), 1);
    assert_eq!(record.outputs[0].source, session());
    assert_eq!(record.outputs[0].number, 41);
    assert_eq!(record.outputs[0].state, "open");
}

/// The review of #1859: a print its creating call gave back is the
/// session's output 3.4 s before GitHub's `createdAt` but not 12 s before; a
/// listing printed 3 s before is not, and a plain print a second before is.
#[test]
fn a_pull_request_its_creating_call_printed_early_is_the_sessions_output_and_a_listing_is_not() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "PR 올려줘");
    chapter(&mut store);
    store
        .connection
        .execute_batch(
            "INSERT INTO repo_names VALUES('acme/app','id:1');
             INSERT INTO prs VALUES('id:1',41,'project:app','feat/x','Made here','https://github.com/acme/app/pull/41',100000000,NULL,NULL,1);
             INSERT INTO prs VALUES('id:1',42,'project:app','feat/y','Listed','https://github.com/acme/app/pull/42',100000000,NULL,NULL,1);
             INSERT INTO prs VALUES('id:1',43,'project:app','feat/z','Printed','https://github.com/acme/app/pull/43',100000000,NULL,NULL,1);
             INSERT INTO prs VALUES('id:1',44,'project:app','feat/w','Made long before','https://github.com/acme/app/pull/44',100000000,NULL,NULL,1);
             INSERT INTO session_prs VALUES('device-a','codex','session-a','/s.jsonl','acme/app',41,99996600,NULL,1);
             INSERT INTO session_prs VALUES('device-a','codex','session-a','/s.jsonl','acme/app',42,99997000,NULL,0);
             INSERT INTO session_prs VALUES('device-a','codex','session-a','/s.jsonl','acme/app',43,99999000,NULL,0);
             INSERT INTO session_prs VALUES('device-a','codex','session-a','/s.jsonl','acme/app',44,99988000,NULL,1);",
        )
        .unwrap();
    store.refresh_ledger_outputs().unwrap();
    let record = store.ledger_record(&session()).unwrap();
    let mut numbers: Vec<u64> = record
        .outputs
        .iter()
        .filter(|output| output.kind == "pr")
        .map(|output| output.number)
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, [41, 43]);
}

/// D-12, D-13: an ask waits on the operator in its session's record, and
/// stays out of the Overview backlog's missed work, which keeps problems.
#[test]
fn an_ask_waits_in_the_record_and_the_row_and_never_reaches_the_backlogs_missed_work() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let project = origin_project("device-a", "acme/app", 0);
    store.apply_project(&project, 500).unwrap();
    request(&mut store, 1, "인터뷰 계속해줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![
                NewMissedWork {
                    kind: MissedKind::Ask,
                    text: "Q4 범위를 정해 주세요".into(),
                    same_as: None,
                    operator_only: None,
                    to_parent: false,
                    quote: None,
                },
                NewMissedWork {
                    kind: MissedKind::Problem,
                    text: "e2e가 로컬에서 깨짐".into(),
                    same_as: None,
                    operator_only: None,
                    to_parent: false,
                    quote: None,
                },
            ],
            ..Default::default()
        },
    );
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        record
            .asks
            .iter()
            .map(|ask| ask.text.as_str())
            .collect::<Vec<_>>(),
        ["Q4 범위를 정해 주세요"]
    );
    let summaries = store.ledger_summaries(&project.key).unwrap();
    let mine = summaries
        .iter()
        .find(|summary| summary.session == session())
        .unwrap();
    assert_eq!(mine.open_missed, 1);
    assert_eq!(
        mine.missed
            .iter()
            .map(|missed| missed.kind.clone())
            .collect::<Vec<_>>(),
        [MissedKind::Problem]
    );
    // The row reads the same open questions the record lists (status-model.md,
    // A question still waiting), and one put away leaves both.
    assert_eq!(mine.asks, record.asks);
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id: record.asks[0].id.clone(),
            status: MissedStatus::Dismissed,
        })
        .unwrap();
    let summaries = store.ledger_summaries(&project.key).unwrap();
    let mine = summaries
        .iter()
        .find(|summary| summary.session == session())
        .unwrap();
    assert!(mine.asks.is_empty());
    assert!(store.ledger_record(&session()).unwrap().asks.is_empty());
}

/// A project with more sessions than the summary names is summarized by its
/// newest ones: the summary once failed whole there, so no row of the
/// project learned of a new question.
#[test]
fn a_project_past_the_session_limit_is_summarized_by_its_newest_sessions() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let project = origin_project("device-a", "acme/app", 0);
    store.apply_project(&project, 500).unwrap();
    let old = |index: usize| SessionIdentity {
        session_id: format!("old-{index}"),
        ..session()
    };
    for index in 0..SUMMARY_SESSION_LIMIT + 5 {
        origin_native(&mut store, &old(index), "/repo", 1_000 + index as u64);
    }
    origin_native(&mut store, &session(), "/repo", 10_000_000);
    request(&mut store, 1, "인터뷰 계속해줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::Ask,
                text: "Q4 범위를 정해 주세요".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    let summaries = store.ledger_summaries(&project.key).unwrap();
    assert_eq!(summaries.len(), SUMMARY_SESSION_LIMIT);
    let mine = summaries
        .iter()
        .find(|summary| summary.session == session())
        .unwrap();
    assert_eq!(mine.asks.len(), 1);
    assert!(summaries.iter().all(|summary| summary.session != old(0)));
    assert!(
        summaries
            .iter()
            .any(|summary| summary.session == old(SUMMARY_SESSION_LIMIT + 4))
    );
}

/// PRD project-panel-results D-20, D-21: a session's summary carries the
/// line its last judged turn left, skipping a turn that left none, and the
/// time of its last `git commit` call, which a later read never moves back.
#[test]
fn a_summary_carries_the_last_turn_line_and_the_last_commit() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let project = origin_project("device-a", "acme/app", 0);
    store.apply_project(&project, 500).unwrap();
    let summary = |store: &LinkStore| {
        store
            .ledger_summaries(&project.key)
            .unwrap()
            .into_iter()
            .find(|summary| summary.session == session())
            .unwrap()
    };
    for (offset, line) in [(1, "테스트를 고쳤어요"), (2, "")] {
        request(&mut store, offset, "계속");
        store
            .apply_ledger_update(&LedgerUpdate::TurnEnd {
                session: session(),
                offset,
                started_at_unix_ms: offset * 1_000 + 500,
                at_unix_ms: offset * 1_000 + 500,
                end: LabelEnd::Done,
                work_author: true,
                answers: vec![crate::links::ledger::AsksAnswer::plain(offset)],
                line: line.into(),
                turn_witness: None,
                judgment: TurnJudgment::default(),
            })
            .unwrap();
    }
    assert_eq!(
        summary(&store).last_line.as_deref(),
        Some("테스트를 고쳤어요")
    );
    assert_eq!(summary(&store).committed_at_unix_ms, None);
    for at in [9_000, 4_000] {
        let facts = hide_session::links::LinkFacts {
            committed_at: Some(at),
            ..Default::default()
        };
        let tx = store.connection.transaction().unwrap();
        apply_reader(&tx, "device-a", "codex", "session-a", &facts).unwrap();
        tx.commit().unwrap();
    }
    assert_eq!(summary(&store).committed_at_unix_ms, Some(9_000));
}

/// Only Claude Code and Codex have `/goal`; the same words typed to another
/// agent stay an ordinary request, with no mark (B15).
#[test]
fn a_goal_command_is_marked_only_in_the_agents_that_have_it() {
    let request = |text: &str| RecordedRequest {
        text: text.into(),
        ..RecordedRequest::default()
    };
    for agent in ["claude", "codex"] {
        let shown = shown_request(agent, request("/goal 출시 전 검수"));
        assert!(shown.goal_command, "{agent}");
        assert_eq!(shown.text, "출시 전 검수");
    }
    let shown = shown_request("pi", request("/goal 출시 전 검수"));
    assert!(!shown.goal_command);
    assert_eq!(shown.text, "/goal 출시 전 검수");
}

/// B12: the operator's reply closes what was asked before it, a turn a
/// letter woke adds an open question once, and a question still waiting
/// after the reply is the one the judgment lists again.
#[test]
fn the_operators_reply_closes_earlier_asks_and_a_repeated_ask_is_one_line() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let ask = |text: &str| NewMissedWork {
        kind: MissedKind::Ask,
        text: text.into(),
        same_as: None,
        operator_only: None,
        to_parent: false,
        quote: None,
    };
    let asks = |store: &LinkStore| {
        store
            .ledger_record(&session())
            .unwrap()
            .asks
            .iter()
            .map(|ask| ask.text.clone())
            .collect::<Vec<_>>()
    };
    request(&mut store, 1, "인터뷰 해줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![ask("Q1 범위를 정해 주세요"), ask("PRD로 넘어갈까요?")],
            ..Default::default()
        },
    );
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset: 2,
            started_at_unix_ms: 2_000,
            at_unix_ms: 2_500,
            end: LabelEnd::Question,
            work_author: false,
            answers: Vec::new(),
            line: String::new(),
            turn_witness: None,
            judgment: TurnJudgment {
                missed: vec![ask("Q1 범위를 정해 주세요")],
                ..Default::default()
            },
        })
        .unwrap();
    assert_eq!(asks(&store), ["Q1 범위를 정해 주세요", "PRD로 넘어갈까요?"]);
    request(&mut store, 3, "Q1은 전체로");
    end(
        &mut store,
        3,
        TurnJudgment {
            missed: vec![ask("PRD로 넘어갈까요?")],
            ..Default::default()
        },
    );
    assert_eq!(asks(&store), ["PRD로 넘어갈까요?"]);
    // A delegated session's parent answers by letter: its turn closes them too.
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset: 4,
            started_at_unix_ms: 4_000,
            at_unix_ms: 4_500,
            end: LabelEnd::Done,
            work_author: false,
            answers: vec![crate::links::ledger::AsksAnswer {
                offset: 4,
                by: crate::links::ledger::AsksAnswered::Parent,
                named: Vec::new(),
            }],
            line: String::new(),
            turn_witness: None,
            judgment: TurnJudgment::default(),
        })
        .unwrap();
    assert!(asks(&store).is_empty());
}

/// B12: a question the operator put away stays away when a turn a letter
/// woke lists it again.
#[test]
fn a_put_away_ask_listed_again_by_a_letter_turn_stays_away() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let ask = || TurnJudgment {
        missed: vec![NewMissedWork {
            kind: MissedKind::Ask,
            text: "PRD로 넘어갈까요?".into(),
            same_as: None,
            operator_only: None,
            to_parent: false,
            quote: None,
        }],
        ..Default::default()
    };
    request(&mut store, 1, "인터뷰 해줘");
    chapter(&mut store);
    end(&mut store, 1, ask());
    let id = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id,
            status: MissedStatus::Dismissed,
        })
        .unwrap();
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset: 2,
            started_at_unix_ms: 2_000,
            at_unix_ms: 2_500,
            end: LabelEnd::Question,
            work_author: false,
            answers: Vec::new(),
            line: String::new(),
            turn_witness: None,
            judgment: ask(),
        })
        .unwrap();
    assert!(store.ledger_record(&session()).unwrap().asks.is_empty());
}

/// Questions of each kind a judgment can list: one anyone holding the answer
/// could give, one only the operator can take (`operator_only`), and one
/// whose kind the judgment did not say, as every line before it was asked.
fn three_asks() -> TurnJudgment {
    let ask = |text: &str, operator_only: Option<bool>| NewMissedWork {
        kind: MissedKind::Ask,
        text: text.into(),
        same_as: None,
        operator_only,
        to_parent: false,
        quote: None,
    };
    TurnJudgment {
        missed: vec![
            ask("설정 변경을 이 PR에 넣을까요?", Some(false)),
            ask("App Store Connect에 전화번호를 넣어 주세요", Some(true)),
            ask("체험 행을 설정 탭에 둘까요?", None),
        ],
        ..Default::default()
    }
}

fn open_ask_texts(store: &LinkStore) -> Vec<String> {
    store
        .ledger_record(&session())
        .unwrap()
        .asks
        .iter()
        .map(|ask| ask.text.clone())
        .collect()
}

/// B12: a parent's letter settles its child's questions but not a step only
/// the operator can take, which a parent cannot take for them; the
/// operator's own answer settles that one too.
#[test]
fn a_parents_answer_leaves_the_operators_own_step_open_and_the_operators_answer_closes_it() {
    use crate::links::ledger::AsksAnswered;
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    assert_eq!(open_ask_texts(&store).len(), 3);
    store
        .apply_ledger_update(&turn_end(
            2,
            Some(AsksAnswered::Parent),
            TurnJudgment::default(),
        ))
        .unwrap();
    assert_eq!(
        open_ask_texts(&store),
        ["App Store Connect에 전화번호를 넣어 주세요"]
    );
    store
        .apply_ledger_update(&turn_end(
            3,
            Some(AsksAnswered::Operator),
            TurnJudgment::default(),
        ))
        .unwrap();
    assert!(open_ask_texts(&store).is_empty());
}

/// The operator's message at `offset` that answers `questions` by name.
fn naming(offset: u64, questions: &[&str]) -> crate::links::ledger::AsksAnswer {
    crate::links::ledger::AsksAnswer {
        offset,
        by: crate::links::ledger::AsksAnswered::Operator,
        named: questions.iter().map(|one| (*one).to_owned()).collect(),
    }
}

/// A turn end at `offset` that the operator's `answers`, all read so far,
/// came before.
fn answered_end(
    offset: u64,
    answers: Vec<crate::links::ledger::AsksAnswer>,
    judgment: TurnJudgment,
) -> LedgerUpdate {
    let mut update = turn_end(offset, None, judgment);
    if let LedgerUpdate::TurnEnd { answers: said, .. } = &mut update {
        *said = answers;
    }
    update
}

/// A message that names the questions it answers closes those alone, the
/// operator's own step and a line of an old record included: the rest stay
/// open as the turn is recorded and once the store is opened again, and a
/// message that names none closes them (docs/status-model.md, A question
/// still waiting).
#[test]
fn an_answer_that_names_its_questions_leaves_the_others_open_until_a_plain_one() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (mut store, _) = LinkStore::open(&path).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    let named = naming(
        2,
        &[
            "App Store Connect에 전화번호를 넣어 주세요",
            "체험 행을 설정 탭에 둘까요?",
        ],
    );
    store
        .apply_ledger_update(&answered_end(
            2,
            vec![named.clone()],
            TurnJudgment::default(),
        ))
        .unwrap();
    assert_eq!(open_ask_texts(&store), ["설정 변경을 이 PR에 넣을까요?"]);
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    assert_eq!(open_ask_texts(&store), ["설정 변경을 이 PR에 넣을까요?"]);
    store
        .apply_ledger_update(&answered_end(
            3,
            vec![named, crate::links::ledger::AsksAnswer::plain(3)],
            TurnJudgment::default(),
        ))
        .unwrap();
    assert!(open_ask_texts(&store).is_empty());
}

/// A question a plain message closed and the same turn listed again goes on
/// from the line it was first asked in, through as many such turns; one
/// answered, and asked in the same words in a later turn, is a new question.
#[test]
fn a_question_listed_again_goes_on_from_the_line_it_was_first_asked_in() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    let asked = |store: &LinkStore| {
        let asks = store.ledger_record(&session()).unwrap().asks;
        let ask = asks
            .into_iter()
            .find(|ask| ask.text == "체험 행을 설정 탭에 둘까요?");
        ask.unwrap()
    };
    let plain = |offset| vec![crate::links::ledger::AsksAnswer::plain(offset)];
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    assert_eq!(asked(&store).first, None);
    let first = asked(&store).id;
    for offset in [2, 3] {
        store
            .apply_ledger_update(&answered_end(offset, plain(offset), three_asks()))
            .unwrap();
        assert_eq!(asked(&store).first, Some(first.clone()), "{offset}");
    }
    store
        .apply_ledger_update(&answered_end(4, plain(4), TurnJudgment::default()))
        .unwrap();
    store
        .apply_ledger_update(&answered_end(5, plain(5), three_asks()))
        .unwrap();
    assert_eq!(asked(&store).first, None);
}

/// A turn stopped or never judged records no end, so what its message
/// answered is taken by the next one that is; an answer a recorded turn took
/// closes nothing again, a question the operator brought back since included.
#[test]
fn an_answer_counts_once_in_the_next_turn_recorded_after_it() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    let asked = store.ledger_record(&session()).unwrap().asks;
    let mark = |store: &mut LinkStore, status: MissedStatus| {
        store
            .apply_ledger_update(&LedgerUpdate::MissedStatus {
                session: session(),
                id: asked[1].id.clone(),
                status,
            })
            .unwrap();
    };
    mark(&mut store, MissedStatus::Dismissed);
    // The turn of the message at 2 was stopped: only the one at 3 is recorded.
    let said = vec![
        naming(2, &[&asked[0].text]),
        naming(3, &[&asked[1].text, &asked[2].text]),
    ];
    store
        .apply_ledger_update(&answered_end(3, said.clone(), TurnJudgment::default()))
        .unwrap();
    assert!(open_ask_texts(&store).is_empty(), "both answers were taken");
    mark(&mut store, MissedStatus::Open);
    store
        .apply_ledger_update(&answered_end(4, said, TurnJudgment::default()))
        .unwrap();
    assert_eq!(open_ask_texts(&store), [asked[1].text.clone()]);
}

/// A question the message did not name, which the turn settled in passing,
/// is folded with Hide AI's reason as in a turn no answer came in; without a
/// reason it stays open.
#[test]
fn a_question_settled_beside_a_named_answer_folds_with_its_reason_and_never_closes() {
    use crate::links::ledger::ResolvedMissedWork;
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    let asked = store.ledger_record(&session()).unwrap().asks;
    let settled =
        |ask: &crate::links::ledger::MissedWork, reason: Option<&str>| ResolvedMissedWork {
            id: ask.id.clone(),
            issue_number: None,
            reason: reason.map(str::to_owned),
        };
    store
        .apply_ledger_update(&answered_end(
            2,
            vec![naming(2, &[&asked[0].text])],
            TurnJudgment {
                resolved: vec![
                    settled(&asked[0], None),
                    settled(&asked[1], None),
                    settled(&asked[2], Some("답하면서 함께 정함")),
                ],
                ..Default::default()
            },
        ))
        .unwrap();
    assert_eq!(open_ask_texts(&store), [asked[1].text.clone()]);
    let folded = store.ledger_record(&session()).unwrap().folded_asks;
    assert_eq!(
        folded
            .iter()
            .map(|ask| (ask.text.clone(), ask.reason.clone()))
            .collect::<Vec<_>>(),
        [(asked[2].text.clone(), Some("답하면서 함께 정함".to_owned()))]
    );
}

/// A question Hide AI reads as settled in a turn no answer came in is
/// folded with the reason it gave, never closed: the operator's own step and
/// a line asked before the mark existed included. One press opens it again,
/// after which neither Hide AI nor a parent's letter settles it, only the
/// operator's answer (docs/status-model.md, A question still waiting).
#[test]
fn a_settled_question_is_folded_with_its_reason_and_one_press_opens_it_for_good() {
    use crate::links::ledger::{AsksAnswered, ResolvedMissedWork};
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    let ids: Vec<String> = store
        .ledger_record(&session())
        .unwrap()
        .asks
        .iter()
        .map(|ask| ask.id.clone())
        .collect();
    let settle = |reason: &str| TurnJudgment {
        resolved: ids
            .iter()
            .map(|id| ResolvedMissedWork {
                id: id.clone(),
                issue_number: None,
                reason: Some(reason.into()),
            })
            .collect(),
        ..Default::default()
    };
    // No reason folds nothing.
    store
        .apply_ledger_update(&turn_end(2, None, settle(" ")))
        .unwrap();
    assert_eq!(open_ask_texts(&store).len(), 3);
    store
        .apply_ledger_update(&turn_end(3, None, settle("리드가 별도 PR로 정함")))
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert!(record.asks.is_empty());
    assert_eq!(
        record
            .folded_asks
            .iter()
            .map(|ask| (ask.text.as_str(), ask.reason.as_deref()))
            .collect::<Vec<_>>(),
        [
            (
                "설정 변경을 이 PR에 넣을까요?",
                Some("리드가 별도 PR로 정함")
            ),
            (
                "App Store Connect에 전화번호를 넣어 주세요",
                Some("리드가 별도 PR로 정함")
            ),
            ("체험 행을 설정 탭에 둘까요?", Some("리드가 별도 PR로 정함")),
        ]
    );
    // The operator's own step, opened again.
    let operator_only = record.folded_asks[1].id.clone();
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id: operator_only.clone(),
            status: MissedStatus::Open,
        })
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.asks.len(), 1);
    assert!(record.asks[0].reopened);
    assert_eq!(record.asks[0].reason, None);
    // Opened by the operator, it is theirs: neither the label nor a
    // parent's letter settles it again.
    store
        .apply_ledger_update(&turn_end(4, None, settle("다시 정리")))
        .unwrap();
    store
        .apply_ledger_update(&turn_end(
            5,
            Some(AsksAnswered::Parent),
            TurnJudgment::default(),
        ))
        .unwrap();
    assert_eq!(
        open_ask_texts(&store),
        ["App Store Connect에 전화번호를 넣어 주세요"]
    );
    store
        .apply_ledger_update(&turn_end(
            6,
            Some(AsksAnswered::Operator),
            TurnJudgment::default(),
        ))
        .unwrap();
    assert!(open_ask_texts(&store).is_empty());
}

/// What an agent's fold of one of its session's questions answers.
fn fold(store: &mut LinkStore, session: SessionIdentity, id: &str, reason: &str) -> FoldAsk {
    match store
        .ledger_call(LedgerCall::FoldAsk {
            session,
            id: id.into(),
            reason: reason.into(),
        })
        .unwrap()
    {
        LedgerAnswer::FoldAsk(fold) => fold,
        other => panic!("a fold answered {other:?}"),
    }
}

/// An agent folds its own question, the operator's own step included, with
/// the line it gave, the way Hide AI folds one; folding it again changes
/// nothing; a question the operator opened again stays theirs; and an id no
/// question of the caller's session has, one of another session's
/// included, folds nothing anywhere (docs/status-model.md, A question still
/// waiting).
#[test]
fn an_agent_folds_its_own_question_and_never_a_reopened_or_another_sessions_one() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    let asks = store.ledger_record(&session()).unwrap().asks;
    let operator_only = asks
        .iter()
        .find(|ask| ask.text.starts_with("App Store"))
        .unwrap()
        .id
        .clone();
    let other = SessionIdentity {
        session_id: "session-b".into(),
        ..session()
    };
    assert_eq!(
        fold(&mut store, other, &operator_only, "다른 세션이 접음"),
        FoldAsk::Unknown
    );
    assert_eq!(open_ask_texts(&store).len(), 3);
    assert_eq!(
        fold(
            &mut store,
            session(),
            &operator_only,
            "운영자가 번호를 넣었다고 알림"
        ),
        FoldAsk::Folded
    );
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.asks.len(), 2);
    assert_eq!(record.folded_asks.len(), 1);
    assert_eq!(record.folded_asks[0].id, operator_only);
    assert_eq!(
        record.folded_asks[0].reason.as_deref(),
        Some("운영자가 번호를 넣었다고 알림")
    );
    assert_eq!(
        fold(&mut store, session(), &operator_only, "다시"),
        FoldAsk::Closed
    );
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id: operator_only.clone(),
            status: MissedStatus::Open,
        })
        .unwrap();
    assert_eq!(
        fold(&mut store, session(), &operator_only, "또 접음"),
        FoldAsk::Reopened
    );
    assert_eq!(open_ask_texts(&store).len(), 3);
    assert_eq!(
        fold(&mut store, session(), "missed-9-9", "없는 질문"),
        FoldAsk::Unknown
    );
    assert!(
        store
            .ledger_call(LedgerCall::FoldAsk {
                session: session(),
                id: asks[0].id.clone(),
                reason: "두 줄\n이유".into(),
            })
            .is_err()
    );
}

/// A prompt gives each open question once: the ones its receipt names are
/// not given again, a question the operator opens again is given again so
/// the agent learns it is theirs, and a closed one is never given.
#[test]
fn a_question_given_to_its_agent_is_given_again_only_once_the_operator_opens_it() {
    use crate::links::ledger::ResolvedMissedWork;
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    store
        .apply_ledger_update(&turn_end(1, None, three_asks()))
        .unwrap();
    let to_give = |store: &LinkStore| -> Vec<String> {
        store
            .asks_to_give(&session(), 8)
            .unwrap()
            .into_iter()
            .map(|ask| ask.id)
            .collect()
    };
    let ids = to_give(&store);
    assert_eq!(ids.len(), 3);
    assert_eq!(store.asks_to_give(&session(), 2).unwrap().len(), 2);
    store
        .apply_ledger_update(&LedgerUpdate::AsksGiven {
            session: session(),
            ids: ids[..2].to_vec(),
            at_unix_ms: 9_000,
        })
        .unwrap();
    assert_eq!(to_give(&store), [ids[2].clone()]);
    store
        .apply_ledger_update(&turn_end(
            2,
            None,
            TurnJudgment {
                resolved: vec![ResolvedMissedWork {
                    id: ids[0].clone(),
                    issue_number: None,
                    reason: Some("에이전트가 정함".into()),
                }],
                ..Default::default()
            },
        ))
        .unwrap();
    assert_eq!(to_give(&store), [ids[2].clone()]);
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id: ids[0].clone(),
            status: MissedStatus::Open,
        })
        .unwrap();
    let given = store.asks_to_give(&session(), 8).unwrap();
    assert_eq!(
        given
            .iter()
            .map(|ask| (ask.id.as_str(), ask.reopened))
            .collect::<Vec<_>>(),
        [(ids[0].as_str(), true), (ids[2].as_str(), false)]
    );
}

/// A version 16 store keeps what each question meant: a line opened again
/// then cannot be told from one the judgment marked as the operator's own
/// step, so each keeps its mark, none reads as opened again, and none was
/// given to its agent yet.
#[test]
fn a_version_16_store_keeps_its_operators_steps_and_opens_none_again() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    {
        let (mut store, _) = LinkStore::open(&path).unwrap();
        request(&mut store, 1, "모바일 출시 맡아줘");
        chapter(&mut store);
        store
            .apply_ledger_update(&turn_end(1, None, three_asks()))
            .unwrap();
        store
            .connection
            .execute_batch(
                "ALTER TABLE ledger_missed DROP COLUMN reopened;
                ALTER TABLE ledger_missed DROP COLUMN given_at;
                PRAGMA user_version=16;",
            )
            .unwrap();
    }
    let (store, _) = LinkStore::open(&path).unwrap();
    let mut rows: Vec<(String, Option<bool>, bool, Option<i64>)> = store
        .connection
        .prepare("SELECT text,operator_only,reopened,given_at FROM ledger_missed ORDER BY text")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    rows.sort();
    assert_eq!(
        rows,
        [
            (
                "App Store Connect에 전화번호를 넣어 주세요".to_owned(),
                Some(true),
                false,
                None
            ),
            (
                "설정 변경을 이 PR에 넣을까요?".to_owned(),
                Some(false),
                false,
                None
            ),
            ("체험 행을 설정 탭에 둘까요?".to_owned(), None, false, None),
        ]
    );
    assert_eq!(store.asks_to_give(&session(), 8).unwrap().len(), 3);
}

/// A question the judgment says the parent agent can answer is kept
/// folded, out of the operator's questions, and asked again it stays that
/// one folded line; one only the operator can take the step of stays open
/// whoever it is addressed to, and one press opens a folded one for good
/// (docs/status-model.md, A question still waiting).
#[test]
fn a_question_for_the_parent_waits_folded_and_one_press_opens_it() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "모바일 출시 맡아줘");
    chapter(&mut store);
    let for_parent = |text: &str, operator_only: bool| NewMissedWork {
        kind: MissedKind::Ask,
        text: text.into(),
        same_as: None,
        operator_only: Some(operator_only),
        to_parent: true,
        quote: None,
    };
    let judgment = || TurnJudgment {
        missed: vec![
            for_parent("127번 슬라이드 칩을 하나로 줄일지", false),
            for_parent("운영자가 캡처를 확인해야 머지 가능", true),
        ],
        ..Default::default()
    };
    store
        .apply_ledger_update(&turn_end(1, None, judgment()))
        .unwrap();
    store
        .apply_ledger_update(&turn_end(2, None, judgment()))
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        open_ask_texts(&store),
        ["운영자가 캡처를 확인해야 머지 가능"]
    );
    assert_eq!(
        record
            .folded_asks
            .iter()
            .map(|ask| (ask.text.as_str(), ask.reason.as_deref()))
            .collect::<Vec<_>>(),
        [("127번 슬라이드 칩을 하나로 줄일지", None)]
    );
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id: record.folded_asks[0].id.clone(),
            status: MissedStatus::Open,
        })
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert!(record.folded_asks.is_empty());
    assert_eq!(record.asks.len(), 2);
}

/// The turn-end update of a turn at `offset`, woken by a letter
/// (`answered` none) or by a message that names no question.
fn turn_end(
    offset: u64,
    answered: Option<crate::links::ledger::AsksAnswered>,
    judgment: TurnJudgment,
) -> LedgerUpdate {
    LedgerUpdate::TurnEnd {
        session: session(),
        offset,
        started_at_unix_ms: offset * 1_000,
        at_unix_ms: offset * 1_000 + 500,
        end: LabelEnd::Question,
        work_author: false,
        answers: answered
            .map(|by| crate::links::ledger::AsksAnswer {
                offset,
                by,
                named: Vec::new(),
            })
            .into_iter()
            .collect(),
        line: String::new(),
        turn_witness: None,
        judgment,
    }
}

fn asks(lines: &[(&str, Option<&str>)]) -> TurnJudgment {
    TurnJudgment {
        missed: lines
            .iter()
            .map(|(text, same_as)| NewMissedWork {
                kind: MissedKind::Ask,
                text: (*text).into(),
                same_as: same_as.map(str::to_owned),
                operator_only: None,
                to_parent: false,
                quote: None,
            })
            .collect(),
        ..Default::default()
    }
}

/// A turn a letter woke words a question still open again and names it by
/// its id: the record keeps the one line, and a question it does not name
/// is a new one.
#[test]
fn an_open_ask_a_letter_turn_rewords_stays_one_line() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "미션 시작해 줘");
    chapter(&mut store);
    end(&mut store, 1, asks(&[("main 커밋을 push할지 결정", None)]));
    let id = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    store
        .apply_ledger_update(&turn_end(
            2,
            None,
            asks(&[
                ("main에 push 안 된 커밋 61개를 push할지 결정", Some(&id)),
                ("Hide 문제를 이슈로 올릴지", None),
            ]),
        ))
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    let lines: Vec<&str> = record.asks.iter().map(|ask| ask.text.as_str()).collect();
    assert_eq!(
        lines,
        ["main 커밋을 push할지 결정", "Hide 문제를 이슈로 올릴지"]
    );
}

/// A question keeps the sentence its answer asks it in, and takes the new
/// one, with its time, when a later answer asks it again; one asked again
/// without a sentence keeps the one it had. When it was first asked stays.
#[test]
fn a_question_keeps_the_sentence_it_was_asked_in_and_takes_the_newer_one() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "미션 시작해 줘");
    chapter(&mut store);
    let quoted = |text: &str, same_as: Option<&str>, quote: Option<&str>| TurnJudgment {
        missed: vec![NewMissedWork {
            kind: MissedKind::Ask,
            text: text.into(),
            same_as: same_as.map(str::to_owned),
            operator_only: None,
            to_parent: false,
            quote: quote.map(str::to_owned),
        }],
        ..Default::default()
    };
    let quote = |store: &LinkStore| {
        let ask = store.ledger_record(&session()).unwrap().asks.remove(0);
        (ask.quote.unwrap(), ask.at_unix_ms, ask.quoted_at_unix_ms)
    };
    end(
        &mut store,
        1,
        quoted("push할지 결정", None, Some("main에 push할까요?")),
    );
    assert_eq!(quote(&store), ("main에 push할까요?".into(), 1_500, None));
    let id = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    store
        .apply_ledger_update(&turn_end(
            2,
            None,
            quoted("push 결정", Some(&id), Some("61개 커밋을 push할까요?")),
        ))
        .unwrap();
    let again = ("61개 커밋을 push할까요?".to_owned(), 1_500, Some(2_500));
    assert_eq!(quote(&store), again);
    store
        .apply_ledger_update(&turn_end(3, None, quoted("push 결정", Some(&id), None)))
        .unwrap();
    assert_eq!(quote(&store), again);
    assert_eq!(store.ledger_record(&session()).unwrap().asks.len(), 1);
}

/// A version 18 store gains the sentence column, and every question it
/// recorded reads as having none.
#[test]
fn a_version_18_store_reads_its_questions_without_a_sentence() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    {
        let (mut store, _) = LinkStore::open(&path).unwrap();
        request(&mut store, 1, "모바일 출시 맡아줘");
        chapter(&mut store);
        store
            .apply_ledger_update(&turn_end(1, None, three_asks()))
            .unwrap();
        store
            .connection
            .execute_batch("ALTER TABLE ledger_missed DROP COLUMN quote; PRAGMA user_version=18;")
            .unwrap();
    }
    let (store, _) = LinkStore::open(&path).unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(record.asks.len() + record.folded_asks.len(), 3);
    assert!(
        record
            .asks
            .iter()
            .chain(&record.folded_asks)
            .all(|ask| ask.quote.is_none())
    );
}

/// A store a released build of version 20 made gains the time a question was
/// asked again, and reads the ones it holds as asked where they were first.
#[test]
fn a_released_version_20_store_takes_the_time_a_question_is_asked_again() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    {
        let (mut store, _) = LinkStore::open(&path).unwrap();
        request(&mut store, 1, "모바일 출시 맡아줘");
        chapter(&mut store);
        store
            .apply_ledger_update(&turn_end(1, None, three_asks()))
            .unwrap();
        store
            .connection
            .execute_batch("ALTER TABLE ledger_missed DROP COLUMN quote_at;")
            .unwrap();
    }
    let (store, _) = LinkStore::open(&path).unwrap();
    let asks = store.ledger_record(&session()).unwrap().asks;
    assert_eq!(asks.len(), 3);
    assert!(asks.iter().all(|ask| ask.quoted_at_unix_ms.is_none()));
}

/// A reply closes the questions before it, so one the turn names by its id
/// and still waits on is listed as this turn's.
#[test]
fn an_ask_named_again_after_a_reply_is_this_turns_line() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "미션 시작해 줘");
    chapter(&mut store);
    end(&mut store, 1, asks(&[("main 커밋을 push할지 결정", None)]));
    let id = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    store
        .apply_ledger_update(&turn_end(
            2,
            Some(crate::links::ledger::AsksAnswered::Operator),
            asks(&[("커밋 61개를 push할지 결정", Some(&id))]),
        ))
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    let lines: Vec<&str> = record.asks.iter().map(|ask| ask.text.as_str()).collect();
    assert_eq!(lines, ["커밋 61개를 push할지 결정"]);
}

/// The questions a turn repeats by id take no place of its new lines, and
/// more new lines than the limit are refused.
#[test]
fn repeated_asks_do_not_count_against_a_turns_new_lines() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "미션 시작해 줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        asks(&[("가", None), ("나", None), ("다", None)]),
    );
    let open = store.ledger_record(&session()).unwrap().asks;
    let ids: Vec<&str> = open.iter().map(|ask| ask.id.as_str()).collect();
    store
        .apply_ledger_update(&turn_end(
            2,
            None,
            asks(&[
                ("가 다시", Some(ids[0])),
                ("나 다시", Some(ids[1])),
                ("다 다시", Some(ids[2])),
                ("라", None),
                ("마", None),
                ("바", None),
            ]),
        ))
        .unwrap();
    assert_eq!(store.ledger_record(&session()).unwrap().asks.len(), 6);
    assert_eq!(
        store.apply_ledger_update(&turn_end(
            3,
            None,
            asks(&[("사", None), ("아", None), ("자", None), ("차", None)]),
        )),
        Err("ledger_judgment_capacity".to_owned())
    );
}

/// B12: the label's `resolved` closes a question only in a turn an answer
/// came in, so text in a letter cannot hide what waits on the operator.
#[test]
fn a_label_cannot_resolve_an_ask_in_a_turn_no_answer_came_in() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "인터뷰 해줘");
    chapter(&mut store);
    end(
        &mut store,
        1,
        TurnJudgment {
            missed: vec![NewMissedWork {
                kind: MissedKind::Ask,
                text: "Q4 범위를 정해 주세요".into(),
                same_as: None,
                operator_only: None,
                to_parent: false,
                quote: None,
            }],
            ..Default::default()
        },
    );
    let id = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset: 2,
            started_at_unix_ms: 2_000,
            at_unix_ms: 2_500,
            end: LabelEnd::Done,
            work_author: false,
            answers: Vec::new(),
            line: String::new(),
            turn_witness: None,
            judgment: TurnJudgment {
                resolved: vec![ResolvedMissedWork {
                    id,
                    issue_number: None,
                    reason: None,
                }],
                ..Default::default()
            },
        })
        .unwrap();
    assert_eq!(store.ledger_record(&session()).unwrap().asks.len(), 1);
}

/// B8: an English summary two lines long is kept, not refused with its batch.
#[test]
fn a_two_line_english_summary_is_kept() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(
        &mut store,
        1,
        "Fix the sidebar and also write the release notes",
    );
    let summary = "w".repeat(SUMMARY_CHARS);
    store
        .apply_ledger_update(&LedgerUpdate::Summaries {
            session: session(),
            summaries: vec![RequestSummary {
                offset: 1,
                summary: summary.clone(),
                answers: None,
            }],
        })
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        record.flows[0].requests[0].summary.as_deref(),
        Some(summary.as_str())
    );
}

/// PRD hide-plan D-30: a version 8 record opens with the plan table, keeps
/// a session's plan beside its record, and deletes it with the session.
#[test]
fn a_version_8_record_keeps_a_plan_beside_its_session_until_the_session_goes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    let (store, _) = LinkStore::open(&path).unwrap();
    store
        .connection
        .execute_batch(
            "DROP TABLE ledger_plans; PRAGMA user_version=8;
             INSERT INTO sessions(device,agent,id,cwd,started_at) VALUES('device-a','codex','session-a','/repo',1000);",
        )
        .unwrap();
    drop(store);
    let (mut store, _) = LinkStore::open(&path).unwrap();
    let plan = crate::plans::Plan {
        session: session(),
        steps: vec![crate::plans::Step {
            key: "core".into(),
            title: "Core events".into(),
            depends_on: Vec::new(),
            status: crate::plans::StepStatus::Working,
            line: Some("events land".into()),
            output: None,
            changed: false,
            change: None,
            delegate: false,
            evidence: None,
            delegation: None,
        }],
        review: crate::plans::Review::Proposed,
        ask: Some("scope moved".into()),
        created_at_unix_ms: 1_000,
        updated_at_unix_ms: 2_000,
        asked_at_unix_ms: Some(2_000),
    };
    store
        .apply_ledger_update(&LedgerUpdate::Plan {
            session: session(),
            plan: Some(Box::new(plan.clone())),
        })
        .unwrap();
    assert_eq!(store.ledger_plans().unwrap(), std::slice::from_ref(&plan));
    assert_eq!(
        store.ledger_record(&session()).unwrap().plan.as_deref(),
        Some(&crate::plans::view_of(&plan, ""))
    );
    store
        .remove_sessions(&[super::super::SessionKey {
            device: session().device_id,
            agent: session().agent,
            id: session().session_id,
        }])
        .unwrap();
    assert!(store.ledger_plans().unwrap().is_empty());
}

fn stopped(store: &mut LinkStore, offset: u64, end: LabelEnd, line: &str, asks: &[&str]) {
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset,
            started_at_unix_ms: offset * 1_000 + 500,
            at_unix_ms: offset * 1_000 + 500,
            end,
            work_author: true,
            answers: Vec::new(),
            line: line.into(),
            turn_witness: None,
            judgment: TurnJudgment {
                missed: asks
                    .iter()
                    .map(|text| NewMissedWork {
                        kind: MissedKind::Ask,
                        text: (*text).into(),
                        same_as: None,
                        operator_only: None,
                        to_parent: false,
                        quote: None,
                    })
                    .collect(),
                ..Default::default()
            },
        })
        .unwrap();
}

fn closing(store: &mut LinkStore, goal: &str, at_unix_ms: u64, closed: Option<&str>) {
    store
        .apply_ledger_update(&LedgerUpdate::Chapter {
            session: session(),
            goal: goal.into(),
            at_unix_ms,
            change: FlowChange::New,
            closed_result: closed.map(str::to_owned),
        })
        .unwrap();
}

/// A pull request this session printed at `sighted`, settled at `merged`
/// or `closed` as the link reader stored it.
fn pull_request(
    store: &mut LinkStore,
    number: u64,
    sighted: u64,
    merged: Option<u64>,
    closed: Option<u64>,
) {
    let null = |at: Option<u64>| at.map_or("NULL".to_owned(), |at| at.to_string());
    store
        .connection
        .execute_batch(&format!(
            "INSERT OR IGNORE INTO repo_names VALUES('acme/app','id:1');
             INSERT INTO prs VALUES('id:1',{number},'project:app','feat/{number}','PR {number}','https://github.com/acme/app/pull/{number}',{sighted},{},{},1);
             INSERT INTO ledger_sightings VALUES('device-a','codex','session-a','pr','acme/app',{number},{sighted});",
            null(closed.or(merged)),
            null(merged),
        ))
        .unwrap();
    store.refresh_ledger_outputs().unwrap();
}

/// D-01, B1, B3: a flow whose pull requests all merged after its line reads
/// as merged; one merged before the line, or one still open, leaves the
/// line; a closed one reads as closed.
#[test]
fn a_flows_pull_requests_settled_after_its_line_stand_for_its_result() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "PR 올려줘");
    closing(&mut store, "기록 화면 구현", 1_000, None);
    stopped(&mut store, 1, LabelEnd::Waiting, "CI 기다림", &[]);
    pull_request(&mut store, 41, 1_200, Some(5_000), None);
    request(&mut store, 2, "다음은 설정 화면");
    closing(&mut store, "설정 화면 구현", 2_000, None);
    stopped(&mut store, 2, LabelEnd::Done, "머지 후 설치까지 끝", &[]);
    pull_request(&mut store, 42, 2_100, Some(2_300), None);
    request(&mut store, 3, "이건 접자");
    closing(&mut store, "검색 시안", 3_000, None);
    stopped(&mut store, 3, LabelEnd::Done, "시안 PR 올림", &[]);
    pull_request(&mut store, 43, 3_100, None, Some(9_000));
    request(&mut store, 4, "알림 고쳐줘");
    closing(&mut store, "알림 수정", 4_000, None);
    stopped(&mut store, 4, LabelEnd::Waiting, "CI 기다림", &[]);
    pull_request(&mut store, 44, 4_100, Some(9_500), None);
    pull_request(&mut store, 45, 4_200, None, None);
    request(&mut store, 5, "다음");
    closing(&mut store, "마무리", 5_000, None);
    let record = store.ledger_record(&session()).unwrap();
    let results: Vec<_> = record
        .flows
        .iter()
        .map(|flow| flow.result.clone())
        .collect();
    assert_eq!(
        results[0],
        Some(FlowResult::Settled(PrSettlement {
            state: SettledState::Merged,
            numbers: vec![41],
            at_unix_ms: 5_000,
        }))
    );
    // Merged before the line: the line already says more.
    assert!(
        matches!(&results[1], Some(FlowResult::Turn(turn)) if turn.line == "머지 후 설치까지 끝")
    );
    assert_eq!(
        results[2],
        Some(FlowResult::Settled(PrSettlement {
            state: SettledState::Closed,
            numbers: vec![43],
            at_unix_ms: 9_000,
        }))
    );
    // One still open: the flow's own end stands, here a wait it moved on from.
    assert!(matches!(&results[3], Some(FlowResult::MovedOn { line, .. }) if line == "CI 기다림"));
    // The top state waits on its own flow's pull requests: #45 is open.
    assert_eq!(record.status.unwrap().settled, None);
    store
        .connection
        .execute("UPDATE prs SET closed_at=9800 WHERE number=45", [])
        .unwrap();
    store.refresh_ledger_outputs().unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        record.status.unwrap().settled,
        Some(PrSettlement {
            state: SettledState::Merged,
            numbers: vec![44],
            at_unix_ms: 9_800,
        })
    );
}

/// D-01, B2: the top state reads only the pull requests of the flow its turn
/// belongs to: an earlier flow's merging later leaves a finished turn's line,
/// one still open there blocks nothing, and a child's printed in the flow
/// counts.
#[test]
fn the_top_state_reads_only_its_own_flows_pull_requests() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "PR 올려줘");
    closing(&mut store, "기록 화면 구현", 1_000, None);
    stopped(&mut store, 1, LabelEnd::Waiting, "CI 기다림", &[]);
    pull_request(&mut store, 41, 1_200, Some(8_000), None);
    pull_request(&mut store, 42, 1_300, None, None);
    request(&mut store, 2, "버그 찾아줘");
    closing(&mut store, "버그 조사", 2_000, None);
    stopped(&mut store, 2, LabelEnd::Done, "버그 3개 찾음", &[]);
    let status = |store: &LinkStore| store.ledger_record(&session()).unwrap().status.unwrap();
    assert_eq!(status(&store).settled, None);
    assert_eq!(status(&store).line, "버그 3개 찾음");
    // A child's pull request printed in this flow is this flow's.
    let child = SessionIdentity {
        session_id: "child".into(),
        ..session()
    };
    store
        .connection
        .execute_batch(
            "INSERT INTO prs VALUES('id:1',46,'project:app','feat/46','PR 46','https://github.com/acme/app/pull/46',2100,9000,9000,1);
             INSERT INTO ledger_sightings VALUES('device-a','codex','child','pr','acme/app',46,2100);",
        )
        .unwrap();
    store
        .apply_ledger_update(&LedgerUpdate::Requests {
            session: child.clone(),
            cwd: "/repo".into(),
            path: None,
            requests: vec![RecordedRequest {
                offset: 1,
                at_unix_ms: 2_050,
                text: "부모가 준 일".into(),
                author: WorkAuthor::Parent,
                ..RecordedRequest::default()
            }],
        })
        .unwrap();
    store
        .apply_parents(&[crate::links::ParentFact {
            device_id: child.device_id.clone(),
            agent: child.agent.clone(),
            session_id: child.session_id.clone(),
            parent_device_id: "device-a".into(),
            parent_agent: "codex".into(),
            parent_session_id: "session-a".into(),
            parent_name: "parent".into(),
        }])
        .unwrap();
    store.refresh_ledger_outputs().unwrap();
    assert_eq!(
        status(&store).settled,
        Some(PrSettlement {
            state: SettledState::Merged,
            numbers: vec![46],
            at_unix_ms: 9_000,
        })
    );
}

/// D-01, B2: the top state shows the current flow's pull requests once all
/// of them settled after its last real turn, but a question, a block or a
/// limit stays on top.
#[test]
fn the_top_state_follows_the_current_flows_settled_pull_requests_unless_it_asks() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "PR 올려줘");
    closing(&mut store, "기록 화면 구현", 1_000, None);
    stopped(&mut store, 1, LabelEnd::Waiting, "CI 기다림", &[]);
    pull_request(&mut store, 41, 1_200, None, None);
    let status = |store: &LinkStore| store.ledger_record(&session()).unwrap().status.unwrap();
    assert_eq!(status(&store).settled, None);
    store
        .connection
        .execute(
            "UPDATE prs SET merged_at=6000,closed_at=6000 WHERE number=41",
            [],
        )
        .unwrap();
    store.refresh_ledger_outputs().unwrap();
    let settled = status(&store).settled.unwrap();
    assert_eq!(
        (settled.state, settled.numbers),
        (SettledState::Merged, vec![41])
    );
    for end in [LabelEnd::Question, LabelEnd::Blocked] {
        let offset = if end == LabelEnd::Question { 2 } else { 3 };
        request(&mut store, offset, "그다음은?");
        stopped(&mut store, offset, end, "배포 대상을 골라 주세요", &[]);
        store
            .connection
            .execute(
                "UPDATE prs SET merged_at=9000,closed_at=9000 WHERE number=41",
                [],
            )
            .unwrap();
        store.refresh_ledger_outputs().unwrap();
        assert_eq!(status(&store).settled, None, "{end:?}");
    }
    request(&mut store, 4, "계속");
    stopped(&mut store, 4, LabelEnd::Limited, "주간 한도", &[]);
    assert_eq!(status(&store).settled, None);
}

/// D-02, D-04, B4, B5, B7: a past flow shows the line the label that closed
/// it gave; without one, a question or a wait it was left on reads as moved
/// on, and a flow whose every turn hit a limit still has a result.
#[test]
fn a_past_flow_shows_its_closing_line_or_reads_as_moved_on() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "인터뷰 해줘");
    closing(&mut store, "기록 인터뷰", 1_000, None);
    stopped(
        &mut store,
        1,
        LabelEnd::Question,
        "Q3 범위를 정해 주세요",
        &[],
    );
    request(&mut store, 2, "PRD로 가자");
    closing(&mut store, "기록 PRD", 2_000, None);
    stopped(&mut store, 2, LabelEnd::Limited, "주간 한도", &[]);
    request(&mut store, 3, "구현해줘");
    // A start and an end that open the same flow both say how the last
    // ended; the later stands.
    closing(&mut store, "기록 구현", 3_000, Some("초안"));
    closing(
        &mut store,
        "기록 화면 구현",
        3_000,
        Some("PRD 작성, 결정 12개"),
    );
    stopped(&mut store, 3, LabelEnd::Waiting, "CI 기다림", &[]);
    request(&mut store, 4, "다음");
    closing(&mut store, "후속 정리", 4_000, None);
    let record = store.ledger_record(&session()).unwrap();
    let results: Vec<_> = record
        .flows
        .iter()
        .map(|flow| flow.result.clone())
        .collect();
    assert_eq!(
        results[0],
        Some(FlowResult::MovedOn {
            line: "Q3 범위를 정해 주세요".into(),
            at_unix_ms: 1_500,
        })
    );
    assert_eq!(
        results[1],
        Some(FlowResult::Closing {
            line: "PRD 작성, 결정 12개".into(),
            at_unix_ms: 3_000,
        })
    );
    assert!(matches!(&results[2], Some(FlowResult::MovedOn { line, .. }) if line == "CI 기다림"));
    // A flow whose only turn hit a limit, followed by none, keeps it.
    request(&mut store, 5, "더");
    stopped(&mut store, 5, LabelEnd::Limited, "주간 한도", &[]);
    closing(&mut store, "끝", 6_000, None);
    let record = store.ledger_record(&session()).unwrap();
    assert!(matches!(
        &record.flows[3].result,
        Some(FlowResult::Turn(TurnOutcome {
            end: LabelEnd::Limited,
            ..
        }))
    ));
}

/// D-01, B2: a turn still running when the next request opened a flow
/// belongs to the flow it began in, for the top state as for the flow list.
#[test]
fn the_top_state_places_its_turn_by_when_it_began() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "PR 올려줘");
    closing(&mut store, "기록 화면 구현", 1_000, None);
    pull_request(&mut store, 41, 1_200, Some(9_000), None);
    request(&mut store, 2, "다음은 설정 화면");
    closing(&mut store, "설정 화면 구현", 2_000, None);
    store
        .apply_ledger_update(&LedgerUpdate::TurnEnd {
            session: session(),
            offset: 1,
            started_at_unix_ms: 1_100,
            at_unix_ms: 2_500,
            end: LabelEnd::Waiting,
            work_author: true,
            answers: Vec::new(),
            line: "CI 기다림".into(),
            turn_witness: None,
            judgment: TurnJudgment::default(),
        })
        .unwrap();
    let record = store.ledger_record(&session()).unwrap();
    assert_eq!(
        record
            .status
            .unwrap()
            .settled
            .map(|settled| settled.numbers),
        Some(vec![41])
    );
}

/// D-03, B6: moving to the next flow closes the questions before it, and
/// asking one again in the new flow opens it again; a question the operator
/// put away stays put away.
#[test]
fn the_next_flow_closes_the_questions_before_it_and_a_later_ask_opens_one_again() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let asks = |store: &LinkStore| {
        store
            .ledger_record(&session())
            .unwrap()
            .asks
            .iter()
            .map(|ask| ask.text.clone())
            .collect::<Vec<_>>()
    };
    request(&mut store, 1, "인터뷰 해줘");
    closing(&mut store, "기록 인터뷰", 1_000, None);
    stopped(
        &mut store,
        1,
        LabelEnd::Question,
        "Q1",
        &["Q1 범위를 정해 주세요", "PRD로 넘어갈까요?"],
    );
    assert_eq!(asks(&store), ["Q1 범위를 정해 주세요", "PRD로 넘어갈까요?"]);
    request(&mut store, 2, "PRD 써줘");
    closing(&mut store, "기록 PRD", 2_000, None);
    assert!(asks(&store).is_empty());
    assert!(
        store
            .ledger_context(&session())
            .unwrap()
            .open_missed
            .iter()
            .all(|missed| missed.kind != MissedKind::Ask)
    );
    stopped(&mut store, 2, LabelEnd::Done, "PRD 작성", &[]);
    assert!(asks(&store).is_empty());
    request(&mut store, 3, "범위 다시 보자");
    stopped(
        &mut store,
        3,
        LabelEnd::Question,
        "Q1",
        &["Q1 범위를 정해 주세요"],
    );
    assert_eq!(asks(&store), ["Q1 범위를 정해 주세요"]);
    // One put away in a past flow stays put away when a later flow asks it.
    let id = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    store
        .apply_ledger_update(&LedgerUpdate::MissedStatus {
            session: session(),
            id,
            status: MissedStatus::Dismissed,
        })
        .unwrap();
    request(&mut store, 4, "다음 화면");
    closing(&mut store, "설정 화면", 4_000, None);
    request(&mut store, 5, "범위는?");
    stopped(
        &mut store,
        5,
        LabelEnd::Question,
        "Q1",
        &["Q1 범위를 정해 주세요"],
    );
    assert!(asks(&store).is_empty());
}

/// The row reads whether the turn it rests on asked a question the operator
/// put away: only the newest judged turn's counts, and bringing the question
/// back takes it away again.
#[test]
fn a_summary_says_the_newest_turns_question_is_put_away_until_it_is_brought_back() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let project = origin_project("device-a", "acme/app", 0);
    store.apply_project(&project, 500).unwrap();
    let away = |store: &LinkStore| {
        store
            .ledger_summaries(&project.key)
            .unwrap()
            .into_iter()
            .find(|summary| summary.session == session())
            .unwrap()
            .ask_put_away_at_unix_ms
    };
    let set = |store: &mut LinkStore, id: &str, status| {
        store
            .apply_ledger_update(&LedgerUpdate::MissedStatus {
                session: session(),
                id: id.to_owned(),
                status,
            })
            .unwrap();
    };
    request(&mut store, 1, "대시보드 정리해줘");
    stopped(
        &mut store,
        1,
        LabelEnd::Question,
        "뺄 카드 고르기",
        &["뺄 카드가 있나요?", "커스텀 뷰어도 넣을까요?"],
    );
    assert_eq!(away(&store), None);
    let first = store.ledger_record(&session()).unwrap().asks[0].id.clone();
    set(&mut store, &first, MissedStatus::Dismissed);
    assert_eq!(away(&store), Some(1_500));
    set(&mut store, &first, MissedStatus::Open);
    assert_eq!(away(&store), None);
    set(&mut store, &first, MissedStatus::Dismissed);
    request(&mut store, 2, "계속");
    stopped(
        &mut store,
        2,
        LabelEnd::Question,
        "색 고르기",
        &["어떤 색으로 할까요?"],
    );
    assert_eq!(away(&store), None, "the newest turn's question stands");
}

/// D-06, B9, B10: the record is named after the flow the operator asked
/// most of, the later on a tie; the pane's title is the current flow's, and
/// a record with no flows keeps its title.
#[test]
fn the_record_is_named_after_its_largest_flow_and_the_pane_keeps_the_current_one() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let project = origin_project("device-a", "acme/app", 0);
    store.apply_project(&project, 500).unwrap();
    request(&mut store, 1, "세션 기록 다시 설계해줘");
    let record = store.ledger_record(&session()).unwrap();
    let untitled = record.title.clone();
    assert_eq!(record.flows.len(), 1);
    closing(&mut store, "세션 기록 설계", 1_000, None);
    request(&mut store, 2, "결과 줄도 넣어줘");
    request(&mut store, 3, "질문 목록도");
    closing(&mut store, "알림 아이콘 교체", 4_000, None);
    request(&mut store, 4, "부엉이로 바꿔줘");
    assert_eq!(
        store.ledger_record(&session()).unwrap().title,
        "세션 기록 설계"
    );
    request(&mut store, 5, "색도");
    request(&mut store, 6, "크기도");
    assert_eq!(
        store.ledger_record(&session()).unwrap().title,
        "알림 아이콘 교체"
    );
    assert_ne!(untitled, "알림 아이콘 교체");
    request(&mut store, 7, "다음은 검색");
    closing(&mut store, "검색 시안", 7_000, None);
    let summaries = store.ledger_summaries(&project.key).unwrap();
    let mine = summaries
        .iter()
        .find(|summary| summary.session == session())
        .unwrap();
    assert_eq!(mine.title, "검색 시안");
    assert_eq!(
        store.ledger_record(&session()).unwrap().title,
        "알림 아이콘 교체"
    );
}

/// An issue read over its limit logs the crossing once; a read that finds the
/// count still over stays quiet, and a read after it falls back under logs
/// nothing, so the next crossing is reported again.
#[test]
fn an_issue_read_over_its_limit_is_reported_once_per_crossing() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "이슈 정리");
    let project = crate::links::ProjectFacts {
        key: "project-a".into(),
        device_id: "device-a".into(),
        workspace_id: "workspace-a".into(),
        root: "/repo".into(),
        repository: Some("owner/repo".into()),
        repository_id: Some("R_1".into()),
        connection_epoch: 0,
        worktrees: Vec::new(),
        prs: Vec::new(),
        prs_read: true,
        outputs: Vec::new(),
    };
    store.apply_project(&project, 1).unwrap();
    let limit = crate::issues::ISSUE_LIMIT as u64;
    let sight = |store: &LinkStore, number: u64| {
        store.connection.execute("INSERT INTO ledger_sightings VALUES('device-a','codex','session-a','issue','owner/repo',?1,1000)",params![number]).unwrap();
    };
    // Reads the project and returns how many records it logged as over the limit.
    let read = |store: &LinkStore| -> (usize, Vec<serde_json::Value>) {
        let (refs, records) =
            crate::diagnostics::capture(|| store.ledger_issue_refs("project-a").unwrap());
        assert!(refs.len() <= crate::issues::ISSUE_LIMIT);
        let over = records
            .into_iter()
            .filter(|record| record["kind"] == "ledger.issue_read_capacity")
            .collect::<Vec<_>>();
        (refs.len(), over)
    };

    for number in 1..=limit + 1 {
        sight(&store, number);
    }
    let (count, first) = read(&store);
    assert_eq!(count, crate::issues::ISSUE_LIMIT);
    assert_eq!(first.len(), 1, "the first read over the limit reports");
    assert_eq!(first[0]["omitted"], 1);

    assert!(read(&store).1.is_empty(), "a read still over stays quiet");

    store
        .connection
        .execute(
            "DELETE FROM ledger_sightings WHERE number>?1",
            params![limit],
        )
        .unwrap();
    let (count, under) = read(&store);
    assert_eq!(count, crate::issues::ISSUE_LIMIT);
    assert!(under.is_empty(), "a read back under reports nothing");

    sight(&store, limit + 1);
    let (_, again) = read(&store);
    assert_eq!(again.len(), 1, "the next crossing reports again");
}

/// A project whose sightings pass their limit answers the issues of its
/// newest sightings, newest first, and logs the cut once, never failing the
/// read.
#[test]
fn an_issue_read_past_its_sighting_limit_answers_the_newest_issues() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "이슈 정리");
    let project = crate::links::ProjectFacts {
        key: "project-a".into(),
        device_id: "device-a".into(),
        workspace_id: "workspace-a".into(),
        root: "/repo".into(),
        repository: Some("owner/repo".into()),
        repository_id: Some("R_1".into()),
        connection_epoch: 0,
        worktrees: Vec::new(),
        prs: Vec::new(),
        prs_read: true,
        outputs: Vec::new(),
    };
    store.apply_project(&project, 1).unwrap();
    // Issue N is sighted at N: the newest sighting is the highest number.
    let sightings = crate::links::SUMMARY_SESSION_LIMIT as i64 + 1;
    store.connection.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?1) INSERT INTO ledger_sightings SELECT 'device-a','codex','session-a','issue','owner/repo',i,i FROM n",params![sightings]).unwrap();

    let (refs, records) =
        crate::diagnostics::capture(|| store.ledger_issue_refs("project-a").unwrap());
    let numbers = refs
        .iter()
        .map(|issue| i64::from(issue.number))
        .collect::<Vec<_>>();
    let newest = (sightings - crate::issues::ISSUE_LIMIT as i64 + 1..=sightings)
        .rev()
        .collect::<Vec<_>>();
    assert_eq!(numbers, newest);
    let over = records
        .iter()
        .filter(|record| record["kind"] == "ledger.issue_read_capacity")
        .collect::<Vec<_>>();
    assert_eq!(over.len(), 1);
    assert_eq!(over[0]["sightings_cut"], true);
}

/// A publish that carries a project over the issue-read limit logs the
/// crossing once and stays quiet while the project remains over. A publish
/// that leaves the project out forgets its state, so when the project comes
/// back over the limit the crossing is logged again.
#[test]
fn a_project_left_out_of_a_publish_reports_its_crossing_again_when_it_returns() {
    struct NoSink;
    impl crate::links::worker::Sink for NoSink {
        fn summaries(
            &self,
            _: std::collections::BTreeMap<String, crate::links::ProjectLinkSummary>,
        ) {
        }
        fn panel(&self, _: u64, _: Result<crate::links::worker::PanelAnswer, String>) {}
        fn filling(&self, _: bool) {}
        fn devices(&self) -> Vec<(String, std::sync::Arc<dyn crate::node_access::NodeLink>)> {
            Vec::new()
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "이슈 정리");
    let project = crate::links::ProjectFacts {
        key: "project-a".into(),
        device_id: "device-a".into(),
        workspace_id: "workspace-a".into(),
        root: "/repo".into(),
        repository: Some("owner/repo".into()),
        repository_id: Some("R_1".into()),
        connection_epoch: 0,
        worktrees: Vec::new(),
        prs: Vec::new(),
        prs_read: true,
        outputs: Vec::new(),
    };
    store.apply_project(&project, 1).unwrap();
    for number in 1..=crate::issues::ISSUE_LIMIT as u64 + 1 {
        store.connection.execute("INSERT INTO ledger_sightings VALUES('device-a','codex','session-a','issue','owner/repo',?1,1000)",params![number]).unwrap();
    }
    let mut state = crate::links::worker::State::new();
    let publish = |state: &mut crate::links::worker::State| -> Vec<serde_json::Value> {
        crate::diagnostics::capture(|| {
            crate::links::worker::publish_summaries(&store, state, &NoSink)
        })
        .1
        .into_iter()
        .filter(|record| record["kind"] == "ledger.issue_read_capacity")
        .collect()
    };

    state.projects = std::sync::Arc::new(vec![project.clone()]);
    let first = publish(&mut state);
    assert_eq!(first.len(), 1, "the first publish over the limit logs once");
    assert_eq!(first[0]["omitted"], 1);
    assert!(
        publish(&mut state).is_empty(),
        "a publish still over stays quiet"
    );

    state.projects = std::sync::Arc::new(Vec::new());
    assert!(
        publish(&mut state).is_empty(),
        "a publish without the project logs nothing"
    );

    state.projects = std::sync::Arc::new(vec![project]);
    let returned = publish(&mut state);
    assert_eq!(
        returned.len(),
        1,
        "the project returns over the limit and logs again"
    );
    assert_eq!(returned[0]["omitted"], 1);
}

fn agent_title(manual: &str, settled: bool) -> LedgerUpdate {
    LedgerUpdate::Title {
        session: session(),
        native_title: Some("자동 제목".into()),
        manual_title: Some(manual.into()),
        state: "seen".into(),
        settled,
    }
}

fn hide_name(name: Option<(&str, &str)>) -> LedgerUpdate {
    LedgerUpdate::Name {
        session: session(),
        name: name.map(|(name, over)| crate::session_names::HideName {
            name: name.into(),
            over: crate::session_names::Settled::Read(Some(over.into())),
        }),
    }
}

/// The name each read of the ledger gives the session: its record (`hide
/// session show`) and its search hit.
fn titled(store: &LinkStore) -> (Option<String>, String) {
    (
        store.ledger_record(&session()).unwrap().manual_title,
        store.ledger_search("기록", false).unwrap()[0].title.clone(),
    )
}

/// A name a person gave the session in Hide names it in every read, until a
/// read of the agent's records that reached the end finds the agent renamed
/// it later; a read still catching up past an older rename moves no title.
/// The ledger keeps the name until the runtime, which settles it, clears it.
#[test]
fn a_hide_name_titles_the_session_until_a_complete_read_finds_a_later_agent_rename() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 첫 요청");
    chapter(&mut store);
    store.apply_ledger_update(&agent_title("A", true)).unwrap();
    store
        .apply_ledger_update(&hide_name(Some(("결제 버그 고치기", "A"))))
        .unwrap();
    let named = (
        Some("결제 버그 고치기".to_owned()),
        "결제 버그 고치기".to_owned(),
    );
    assert_eq!(titled(&store), named);
    // A read that starts over reads the agent's older rename on its first page.
    store
        .apply_ledger_update(&agent_title("A0", false))
        .unwrap();
    assert_eq!(titled(&store), named);
    store.apply_ledger_update(&agent_title("A", true)).unwrap();
    assert_eq!(titled(&store), named);
    // The label worker reads the agent's own title back, not Hide's.
    let LedgerAnswer::Metadata(Some(saved)) =
        store.ledger_call(LedgerCall::Metadata(session())).unwrap()
    else {
        panic!("the session's titles are missing")
    };
    assert_eq!(saved.manual_title.as_deref(), Some("A"));
    assert_eq!(store.ledger_session_names().unwrap().len(), 1);
    // The agent renamed the session after Hide did: every read says so at
    // once, and the runtime's clear follows.
    store.apply_ledger_update(&agent_title("B", true)).unwrap();
    assert_eq!(titled(&store), (Some("B".into()), "B".into()));
    store.apply_ledger_update(&hide_name(None)).unwrap();
    assert!(store.ledger_session_names().unwrap().is_empty());
    store.apply_ledger_update(&agent_title("A", true)).unwrap();
    assert_eq!(titled(&store).0.as_deref(), Some("A"));
}

/// Without a Hide name too, the manual title is the last complete read's:
/// a read short of the end reads an older rename first, and the ledger keeps
/// the title it had until the read reaches the end.
#[test]
fn a_read_short_of_the_end_leaves_the_manual_title_as_the_last_complete_read_left_it() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 첫 요청");
    chapter(&mut store);
    // A first read that stops short knows no manual title yet.
    store
        .apply_ledger_update(&agent_title("A0", false))
        .unwrap();
    assert_eq!(titled(&store).0, None);
    store.apply_ledger_update(&agent_title("A", true)).unwrap();
    store
        .apply_ledger_update(&agent_title("A0", false))
        .unwrap();
    assert_eq!(titled(&store), (Some("A".into()), "A".into()));
}

/// A name given before any complete read of the session names it in every
/// read whatever the ledger's manual title, until the runtime settles it.
#[test]
fn a_name_given_before_any_complete_read_titles_the_session() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 첫 요청");
    chapter(&mut store);
    store.apply_ledger_update(&agent_title("A", true)).unwrap();
    let unread = crate::session_names::HideName {
        name: "이름".into(),
        over: crate::session_names::Settled::Unread,
    };
    store
        .apply_ledger_update(&LedgerUpdate::Name {
            session: session(),
            name: Some(unread.clone()),
        })
        .unwrap();
    assert_eq!(titled(&store), (Some("이름".into()), "이름".into()));
    assert_eq!(store.ledger_session_names().unwrap(), [(session(), unread)]);
}

/// Clearing a Hide name gives the session back the agent's own name.
#[test]
fn a_cleared_hide_name_leaves_the_agents_own_title() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    request(&mut store, 1, "기록 첫 요청");
    chapter(&mut store);
    store.apply_ledger_update(&agent_title("A", true)).unwrap();
    store
        .apply_ledger_update(&hide_name(Some(("이름", "A"))))
        .unwrap();
    store.apply_ledger_update(&hide_name(None)).unwrap();
    assert_eq!(titled(&store), (Some("A".into()), "A".into()));
}

#[test]
fn a_version_19_store_takes_hide_names() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    {
        let (mut store, _) = LinkStore::open(&path).unwrap();
        request(&mut store, 1, "기록 첫 요청");
        chapter(&mut store);
        store.apply_ledger_update(&agent_title("A", true)).unwrap();
        store
            .connection
            .execute_batch(
                "ALTER TABLE ledger_titles DROP COLUMN hide_name; \
                 ALTER TABLE ledger_titles DROP COLUMN hide_over; \
                 ALTER TABLE ledger_titles DROP COLUMN hide_over_read; PRAGMA user_version=19;",
            )
            .unwrap();
    }
    let (mut store, _) = LinkStore::open(&path).unwrap();
    assert_eq!(titled(&store).0.as_deref(), Some("A"));
    store
        .apply_ledger_update(&hide_name(Some(("이름", "A"))))
        .unwrap();
    assert_eq!(titled(&store).0.as_deref(), Some("이름"));
}

/// A store an earlier build of version 20 made has its names without the
/// read state of `hide_over`: it gains the column, and the names it holds
/// keep the title they were given over.
#[test]
fn a_first_version_20_store_takes_the_read_state_of_its_names() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.sqlite3");
    {
        let (mut store, _) = LinkStore::open(&path).unwrap();
        request(&mut store, 1, "기록 첫 요청");
        chapter(&mut store);
        store.apply_ledger_update(&agent_title("A", true)).unwrap();
        store
            .apply_ledger_update(&hide_name(Some(("이름", "A"))))
            .unwrap();
        store
            .connection
            .execute_batch("ALTER TABLE ledger_titles DROP COLUMN hide_over_read;")
            .unwrap();
    }
    let (mut store, _) = LinkStore::open(&path).unwrap();
    assert_eq!(
        store.ledger_session_names().unwrap()[0].1.over,
        crate::session_names::Settled::Read(Some("A".into()))
    );
    store.apply_ledger_update(&agent_title("B", true)).unwrap();
    assert_eq!(titled(&store).0.as_deref(), Some("B"));
}

/// PRD bot-thread-analysis D-09, D-11, D-14, B9, B11, B16, B17: a Hide Bot
/// thread's conversation is in each project its record names, its lines
/// named by the thread; one that names no project is in none; once the
/// thread is gone its open lines leave, and a line a backlog item took stays,
/// its origin naming the thread gone at the line's item.
#[test]
fn a_thread_is_in_each_project_it_worked_in_and_its_open_lines_leave_with_it() {
    let directory = tempfile::tempdir().unwrap();
    let (mut store, _) = LinkStore::open(&directory.path().join("links.sqlite3")).unwrap();
    let project = origin_project("device-a", "acme/app", 0);
    store.apply_project(&project, 500).unwrap();
    let follow_up = |text: &str| NewMissedWork {
        kind: MissedKind::FollowUp,
        text: text.into(),
        same_as: None,
        operator_only: None,
        to_parent: false,
        quote: None,
    };
    let thread = SessionIdentity::thread("device-a", 75);
    let elsewhere = SessionIdentity::thread("device-a", 76);
    for (identity, places) in [
        (&thread, vec![("device-a".to_owned(), "/repo".to_owned())]),
        (&elsewhere, Vec::new()),
    ] {
        for update in [
            LedgerUpdate::Requests {
                session: identity.clone(),
                cwd: String::new(),
                path: None,
                requests: vec![RecordedRequest {
                    offset: 4,
                    at_unix_ms: 4_000,
                    text: "릴리스 준비해줘".into(),
                    author: WorkAuthor::Operator,
                    ..RecordedRequest::default()
                }],
            },
            LedgerUpdate::Thread {
                session: identity.clone(),
                bot: "bot-2".into(),
                bot_name: "지킬".into(),
                places,
            },
            LedgerUpdate::TurnEnd {
                session: identity.clone(),
                offset: 4,
                started_at_unix_ms: 4_000,
                at_unix_ms: 4_500,
                end: LabelEnd::Done,
                work_author: true,
                answers: vec![crate::links::ledger::AsksAnswer::plain(4)],
                line: "준비했어요".into(),
                turn_witness: None,
                judgment: TurnJudgment {
                    missed: vec![follow_up("tray 동작 확인 못함"), follow_up("문서 갱신")],
                    ..Default::default()
                },
            },
        ] {
            store.apply_ledger_update(&update).unwrap();
        }
    }
    let summaries = store.ledger_summaries(&project.key).unwrap();
    let sessions: Vec<_> = summaries.iter().map(|summary| &summary.session).collect();
    assert_eq!(sessions, [&thread], "only the thread that worked here");
    // A write to the thread reaches its projects' next summary pass.
    let reach = store
        .session_reach(&std::collections::BTreeSet::from([thread.clone()]))
        .unwrap();
    assert!(
        reach
            .places
            .contains(&("device-a".to_owned(), "/repo".to_owned())),
        "{:?}",
        reach.places
    );
    let summary = &summaries[0];
    assert_eq!(
        summary.thread,
        Some(ThreadSource {
            bot: "bot-2".into(),
            bot_name: "지킬".into(),
            number: 75,
            item: None,
            gone: false,
        })
    );
    assert_eq!(summary.open_missed, 2);
    assert!(summary.missed.iter().all(|missed| missed.turn_offset == 4));

    let taken = summary
        .missed
        .iter()
        .find(|missed| missed.text == "문서 갱신")
        .unwrap()
        .id
        .clone();
    let key = "local:/repo#3".to_owned();
    store
        .ledger_call(LedgerCall::BacklogLocal {
            source: MissedSource {
                session: thread.clone(),
                id: taken,
            },
            backlog_key: key.clone(),
        })
        .unwrap();
    store
        .apply_ledger_update(&LedgerUpdate::ThreadGone {
            session: thread.clone(),
        })
        .unwrap();
    let left: Vec<_> = store
        .ledger_record(&thread)
        .unwrap()
        .missed
        .into_iter()
        .map(|missed| (missed.text, missed.status))
        .collect();
    assert_eq!(left, [("문서 갱신".to_owned(), MissedStatus::Backlog)]);
    assert!(
        store.ledger_summaries(&project.key).unwrap().is_empty(),
        "a gone thread is in no project's list"
    );
    let LedgerAnswer::Origin(Some(origin)) = store
        .ledger_call(LedgerCall::BacklogOrigin {
            target: BacklogTarget::for_project("device-a", "/repo", &key).unwrap(),
        })
        .unwrap()
    else {
        panic!("expected the item's origin")
    };
    assert_eq!(
        origin.thread,
        Some(ThreadSource {
            bot: "bot-2".into(),
            bot_name: "지킬".into(),
            number: 75,
            item: Some(4),
            gone: true,
        })
    );
}
