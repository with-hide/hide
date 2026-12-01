//! A window's call on Hide Bot's threads (PRD hide-bot-threads D-02, B15,
//! B24, B46): a post or a reply with its files, a page of a thread, older
//! threads, a waiting post taken back, each answered to this window alone
//! as `desk_thread_result`. A send's staged files are committed here, only
//! after the core admitted the message, so a refused one leaves the box its
//! words and files; the paths the agent receives are hided's own.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::attachments::Attachments;
use crate::core::CoreHandle;

/// The frame a window sends: `{"schema_version":2,"kind":"desk_thread_call",
/// "payload":{"request_id":…,"call":{"send":{…}}}}`.
pub const KIND: &str = "desk_thread_call";

/// Asks the core on a blocking task, since the call waits on the core's
/// owner thread, and hands the answer frame to the window's socket loop; a
/// window gone by then drops it.
pub fn spawn(
    core: &Arc<CoreHandle>,
    attachments: &Arc<Attachments>,
    event: Value,
    frames: tokio::sync::mpsc::Sender<String>,
) {
    let core = Arc::clone(core);
    let attachments = Arc::clone(attachments);
    tokio::spawn(async move {
        let request_id = request_id(&event);
        let frame = tokio::task::spawn_blocking(move || {
            answer(
                &event,
                &Committer {
                    core: &core,
                    attachments: &attachments,
                },
            )
        })
        .await
        .unwrap_or_else(|error| {
            hide_core::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_call_failed",
                "request_id": request_id, "reason": error.to_string(),
            }));
            result(&request_id, Err("desk_thread_unavailable".to_owned()))
        });
        let _ = frames.send(frame.to_string()).await;
    });
}

/// What a call needs of hided: the core, and the commit of staged files.
trait Calls {
    fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String>;
    fn commit(&self, stages: &[String]) -> Result<Value, String>;
}

struct Committer<'a> {
    core: &'a CoreHandle,
    attachments: &'a Attachments,
}

impl Calls for Committer<'_> {
    fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String> {
        self.core.desk_thread_call(call)
    }

    /// The staged files, committed into Desk's folder beside the files it
    /// still has to send, which its cap never removes.
    fn commit(&self, stages: &[String]) -> Result<Value, String> {
        let in_use = self.core.desk_files_in_use()?;
        let files = self
            .attachments
            .commit_named(stages, &in_use)
            .map_err(str::to_owned)?;
        serde_json::to_value(files).map_err(|_| "attachments".to_owned())
    }
}

fn request_id(event: &Value) -> String {
    event
        .pointer("/payload/request_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The `desk_thread_result` frame for `event`. A frame with no request id,
/// no call the core reads, or a send that names hided's own fields is
/// refused before the core is asked.
fn answer(event: &Value, calls: &impl Calls) -> Value {
    let request_id = request_id(event);
    if request_id.is_empty() {
        return result(&request_id, Err(INVALID.to_owned()));
    }
    let Some(call) = event.pointer("/payload/call").cloned() else {
        return result(&request_id, Err(INVALID.to_owned()));
    };
    result(&request_id, run(call, calls))
}

const INVALID: &str = "desk_thread_call_invalid";

fn run(call: Value, calls: &impl Calls) -> Result<Value, String> {
    let Some(send) = call.get("send") else {
        let call = serde_json::from_value(call).map_err(|_| INVALID.to_owned())?;
        return calls.call(call);
    };
    let mut send = send.as_object().cloned().ok_or(INVALID)?;
    // A window never writes a path an agent receives, nor checks for hided.
    if ["files", "check", "staged"]
        .iter()
        .any(|key| send.contains_key(*key))
    {
        return Err(INVALID.to_owned());
    }
    let stages: Vec<String> = match send.remove("stages") {
        Some(stages) => serde_json::from_value(stages).map_err(|_| INVALID.to_owned())?,
        None => Vec::new(),
    };
    let parse = |send: serde_json::Map<String, Value>| {
        serde_json::from_value::<hide_core::DeskThreadSend>(Value::Object(send))
            .map_err(|_| INVALID.to_owned())
    };
    if stages.is_empty() {
        return calls.call(hide_core::DeskThreadCall::Send(parse(send)?));
    }
    let mut check = parse(send.clone())?;
    check.check = true;
    check.staged = stages.len();
    calls.call(hide_core::DeskThreadCall::Send(check))?;
    send.insert("files".into(), calls.commit(&stages)?);
    calls.call(hide_core::DeskThreadCall::Send(parse(send)?))
}

fn result(request_id: &str, answer: Result<Value, String>) -> Value {
    let payload = match answer {
        Ok(value) => json!({"request_id": request_id, "ok": true, "value": value}),
        Err(code) => json!({"request_id": request_id, "ok": false, "code": code}),
    };
    json!({"type": "desk_thread_result", "payload": payload})
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A core that answers as told and records each call, and a commit
    /// that names each stage's file.
    #[derive(Default)]
    struct Recorded {
        calls: Mutex<Vec<Value>>,
        refuse_check: Option<&'static str>,
    }

    impl Calls for Recorded {
        fn call(&self, call: hide_core::DeskThreadCall) -> Result<Value, String> {
            let hide_core::DeskThreadCall::Send(send) = &call else {
                self.calls.lock().unwrap().push(json!("other"));
                return Ok(json!({"rows": [], "more": false}));
            };
            self.calls.lock().unwrap().push(json!({
                "check": send.check,
                "staged": send.staged,
                "files": send.files.iter().map(|file| file.path.clone()).collect::<Vec<_>>(),
            }));
            match self.refuse_check.filter(|_| send.check) {
                Some(code) => Err(code.to_owned()),
                None => Ok(json!({"thread": 4})),
            }
        }

        fn commit(&self, stages: &[String]) -> Result<Value, String> {
            Ok(Value::Array(
                stages
                    .iter()
                    .map(|stage| json!({"name": stage, "bytes": 1, "path": format!("/desk/{stage}")}))
                    .collect(),
            ))
        }
    }

    fn event(call: Value) -> Value {
        json!({"schema_version": 2, "kind": KIND, "payload": {"request_id": "r1", "call": call}})
    }

    #[test]
    fn a_post_with_files_is_checked_then_sent_with_the_paths_hided_committed() {
        let core = Recorded::default();
        let frame = answer(
            &event(json!({"send": {"text": "봐 줘", "stages": ["a.png"]}})),
            &core,
        );
        assert_eq!(frame["type"], "desk_thread_result");
        assert_eq!(
            frame["payload"],
            json!({"request_id": "r1", "ok": true, "value": {"thread": 4}})
        );
        assert_eq!(
            *core.calls.lock().unwrap(),
            [
                json!({"check": true, "staged": 1, "files": []}),
                json!({"check": false, "staged": 0, "files": ["/desk/a.png"]}),
            ]
        );
    }

    #[test]
    fn a_refused_check_commits_nothing_and_answers_its_code() {
        let core = Recorded {
            refuse_check: Some("desk_posts_full"),
            ..Recorded::default()
        };
        let frame = answer(
            &event(json!({"send": {"text": "하나 더", "stages": ["a.png"]}})),
            &core,
        );
        assert_eq!(
            frame["payload"],
            json!({"request_id": "r1", "ok": false, "code": "desk_posts_full"})
        );
        assert_eq!(core.calls.lock().unwrap().len(), 1, "no send after it");
    }

    #[test]
    fn a_window_that_writes_hided_s_own_fields_or_no_call_is_refused_before_the_core() {
        for call in [
            json!({"send": {"text": "x", "files": [{"name": "a", "bytes": 1, "path": "/etc/passwd"}]}}),
            json!({"send": {"text": "x", "check": true}}),
            json!({"launch": {}}),
        ] {
            let core = Recorded::default();
            let frame = answer(&event(call.clone()), &core);
            assert_eq!(frame["payload"]["code"], INVALID, "{call}");
            assert!(core.calls.lock().unwrap().is_empty(), "{call}");
        }
        let frame = answer(
            &json!({"payload": {"call": {"list": {"before": 9}}}}),
            &Recorded::default(),
        );
        assert_eq!(frame["payload"]["code"], INVALID);
    }

    /// The frame and the call are the ones `contracts/hided-ws.schema.json`
    /// names: the frame type, its payload's keys, and a send that holds
    /// none of hided's own fields.
    #[test]
    fn the_contract_names_the_frame_its_payload_and_a_send_without_hided_s_fields() {
        let schema: Value =
            serde_json::from_str(include_str!("../../contracts/hided-ws.schema.json")).unwrap();
        let frames = &schema["$defs"]["serverFrame"]["properties"]["type"]["enum"];
        assert!(
            frames
                .as_array()
                .unwrap()
                .contains(&json!("desk_thread_result"))
        );
        let keys = |value: &Value| -> Vec<String> {
            let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
            keys.sort();
            keys
        };
        let payload = keys(&schema["$defs"]["deskThreadResult"]["properties"]);
        for answer in [Ok(json!({})), Err("thread_not_found".to_owned())] {
            for key in keys(&result("r1", answer)["payload"]) {
                assert!(payload.contains(&key), "{key}");
            }
        }
        let send = keys(
            &schema["$defs"]["deskThreadCall"]["properties"]["call"]["properties"]["send"]["properties"],
        );
        assert_eq!(
            send,
            ["again", "kept", "mentions", "stages", "text", "thread"]
        );
        let core = Recorded::default();
        answer(
            &event(
                json!({"send": {"thread": 2, "text": "x", "mentions": [], "stages": [], "kept": [], "again": 0}}),
            ),
            &core,
        );
        assert_eq!(
            core.calls.lock().unwrap().len(),
            1,
            "every field the contract names is read"
        );
    }

    #[test]
    fn a_read_goes_to_the_core_as_it_is() {
        let core = Recorded::default();
        let frame = answer(&event(json!({"list": {"before": 9}})), &core);
        assert_eq!(
            frame["payload"]["value"],
            json!({"rows": [], "more": false})
        );
        assert_eq!(*core.calls.lock().unwrap(), [json!("other")]);
    }
}
