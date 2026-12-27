//! A phone over Hide's relay reads what an agent opened, on this machine and
//! on a connected device alike, with no desktop window: a real core, the
//! production relay (`hide-relay`) on a loopback port and a real device over
//! SSH (mission-177); and what an agent it starts on either is given.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hide_relay_protocol::qr::PairingQr;
use serde_json::{Value, json};

use super::fixture::{self, Agent, Fixture, quote, successful, wait_for};
use crate::bot_relay::Relay;
use crate::mobile::{event, mobile_frame, shell};
use crate::mobile_relay::{Phone, next_frame, send_phone};

/// A phone's session, confirming each message as its app does.
struct Session {
    phone: Phone,
    received: u64,
    asked: u64,
}

impl Session {
    async fn next(&mut self) -> Result<Value> {
        let frame = next_frame(&mut self.phone)
            .await
            .context("the phone's connection ended or went quiet")?;
        self.received += 1;
        let ack = json!({"type": "ack", "received": self.received});
        send_phone(&mut self.phone, ack).await;
        Ok(frame)
    }

    async fn until(&mut self, wanted: impl Fn(&Value) -> bool) -> Result<Value> {
        loop {
            let frame = self.next().await?;
            if wanted(&frame) {
                return Ok(frame);
            }
        }
    }

    /// Asks one read of `place` and returns its last frame, with the bytes
    /// of its chunks.
    async fn read(&mut self, place: &Value, fields: Value) -> Result<(Value, Vec<u8>)> {
        self.asked += 1;
        let id = format!("read-{}", self.asked);
        let mut ask = place.clone();
        let named = ask.as_object_mut().context("a place")?;
        named.extend(fields.as_object().context("fields")?.clone());
        named.insert("request_id".to_owned(), json!(id));
        send_phone(&mut self.phone, ask).await;
        let (mut head, mut bytes) = (Value::Null, Vec::new());
        loop {
            let frame = self
                .until(|frame| frame["request_id"] == id.as_str())
                .await?;
            match frame["type"].as_str() {
                Some("look_head") => head = frame,
                Some("look_chunk") => {
                    bytes.extend(STANDARD.decode(frame["data"].as_str().context("data")?)?);
                }
                Some("look_end") => return Ok((head, bytes)),
                _ => return Ok((frame, bytes)),
            }
        }
    }
}

/// Commits a file to the agent's project and changes a line of it, with a
/// PDF beside it, and opens both from the agent's pane.
fn open_results(agent: &Agent, pdf: &[u8]) -> Result<()> {
    let project = agent.environment.home.join("project");
    let git = |arguments: &[&str]| -> Result<()> {
        let mut command = agent.environment.command("/usr/bin/git");
        command
            .arg("-C")
            .arg(&project)
            .args(["-c", "user.name=fixture"])
            .args(["-c", "user.email=fixture@example.invalid"])
            .args(arguments);
        successful(command).map(|_| ())
    };
    std::fs::write(project.join("total.txt"), "one\ntwo\nthree\n")?;
    git(&["add", "total.txt"])?;
    git(&["commit", "-q", "-m", "fixture"])?;
    std::fs::write(project.join("total.txt"), "one\nTWO\nthree\n")?;
    std::fs::write(project.join("report.pdf"), pdf)?;
    for (topic, name) in [("file", "report.pdf"), ("diff", "total.txt")] {
        let path = project.join(name);
        wait_for("the View opened from the pane", || {
            let ran = agent.run_in_pane(&command(&agent.hide, topic, &path))?;
            // The device's link and the panes come back after the restart.
            Ok((ran.status == 0).then_some(()))
        })?;
    }
    Ok(())
}

fn command(hide: &Path, topic: &str, path: &Path) -> String {
    format!("{} {topic} open {}", quote(hide), quote(path))
}

async fn pair(fixture: &Fixture, relay: &Relay) -> Result<Session> {
    let mut window = shell(fixture.screen.port, &fixture.screen.token).await;
    event(&mut window, "mobile_show_code", json!({})).await;
    let shown = mobile_frame(&mut window, |frame| frame["qr"].is_string()).await;
    let qr = PairingQr::decode(shown["qr"].as_str().context("the QR")?)
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    let mut phone = Phone::open_at(&relay.url, &qr, &[]).await;
    let first = json!({
        "client_kind": "phone", "pair": qr.code, "name": "Phone",
        "acks": true, "pdf": true, "usage": true,
    });
    send_phone(&mut phone, first).await;
    let mut session = Session {
        phone,
        received: 0,
        asked: 0,
    };
    let hello = session.until(|frame| frame["type"] == "hello").await?;
    ensure!(hello["look_code"] == true, "{hello}");
    Ok(session)
}

/// The changed lines and the PDF an agent opened reach the phone over the
/// relay with no window attached, read on the machine that holds them; the
/// phone names a View and a place in a list, and is sent no path of either
/// machine's account.
#[test]
#[ignore = "external lane requires this worktree's CLI binaries (scripts/verify-cargo.sh cli)"]
fn a_phone_reads_a_devices_changed_code_and_pdf_as_this_machines() -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let relay = runtime.block_on(Relay::start());
    Fixture::journey(|fixture| {
        let url = relay.url.clone();
        fixture.local.environment.set("HIDE_RELAY_URL", url);
        // The restarted core reads the stand-ins' conversations as hours old
        // and would put them to sleep under the commands they run.
        // Sleep is off (0, `agent_sleep::stored_after_hours`) before it starts.
        fixture.restart_core(|saved| {
            saved["agent_sleep_hours"] = json!(0);
            Ok(())
        })?;
        let mut session = runtime.block_on(pair(fixture, &relay))?;
        let usage = runtime.block_on(session.until(|frame| frame["type"] == "usage"))?;
        ensure!(usage["preferences"]["pinned"].is_array(), "{usage}");

        let own = hide_platform::host::machine_id().map_err(|error| anyhow::anyhow!("{error}"))?;
        for (agent, device) in [
            (&fixture.local, own.as_str()),
            (&fixture.remote, fixture::DEVICE),
        ] {
            // Each machine's PDF is its own, past one relay frame.
            let mut pdf = format!("%PDF-1.7\n% {device}\n").into_bytes();
            pdf.extend((0..1_500_000_u32).map(|at| (at % 251) as u8));
            open_results(agent, &pdf)?;
            let place = json!({"device_id": device, "pane_id": agent.pane});
            runtime.block_on(async {
                let mut open = place.clone();
                open["type"] = json!("open");
                send_phone(&mut session.phone, open).await;
                let looks = session
                    .until(|frame| {
                        frame["type"] == "looks"
                            && frame["pane_id"] == agent.pane.as_str()
                            && frame["views"]
                                .as_array()
                                .is_some_and(|views| views.len() == 2)
                    })
                    .await?;
                let account = agent.environment.home.to_string_lossy().into_owned();
                ensure!(!looks.to_string().contains(&account), "{looks}");
                let view = |kind: &str| -> Result<String> {
                    let rows = looks["views"].as_array().context("views")?;
                    let row = rows
                        .iter()
                        .find(|row| row["kind"] == kind)
                        .with_context(|| format!("no {kind} in {looks}"))?;
                    Ok(row["id"].as_str().context("an id")?.to_owned())
                };

                let ask = json!({"type": "look_open", "view_id": view("pdf")?});
                let (head, bytes) = session.read(&place, ask).await?;
                ensure!(head["mode"] == "pdf", "{head}");
                ensure!(bytes == pdf, "{} bytes of the PDF came", bytes.len());

                let changes = view("changes")?;
                let ask = json!({"type": "look_open", "view_id": changes});
                let (list, _) = session.read(&place, ask).await?;
                ensure!(list["type"] == "look_changes", "{list}");
                let files = list["files"].as_array().context("files")?;
                let at = files
                    .iter()
                    .position(|file| file["path"] == "total.txt")
                    .with_context(|| format!("the changed file in {list}"))?;
                let ask = json!({
                    "type": "look_code", "view_id": changes,
                    "list": list["request_id"], "file": at,
                });
                let (head, lines) = session.read(&place, ask).await?;
                ensure!(head["mode"] == "diff", "{head}");
                let lines = String::from_utf8(lines)?;
                ensure!(
                    lines == "@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n",
                    "{lines}"
                );
                Ok(())
            })?;
        }
        Ok(())
    })
}

/// Uploads `bytes` under `stage`, as the phone does.
async fn upload(session: &mut Session, stage: &str, name: &str, bytes: &[u8]) -> Result<()> {
    let begin = json!({"type": "attach_begin", "stage": stage, "name": name, "size": bytes.len()});
    let chunks = bytes.chunks(12_000).enumerate().map(|(seq, part)| {
        json!({"type": "attach_chunk", "stage": stage, "seq": seq, "data": STANDARD.encode(part)})
    });
    let end = json!({"type": "attach_end", "stage": stage});
    for frame in std::iter::once(begin).chain(chunks).chain([end]) {
        send_phone(&mut session.phone, frame).await;
        let ack = session
            .until(|frame| frame["type"] == "attach_ack" && frame["stage"] == stage)
            .await?;
        ensure!(ack["failed"].is_null(), "{ack}");
    }
    Ok(())
}

/// A start from the phone gives its agent the attached files as a reply
/// does: their paths, quoted, before the words, each a file of the machine
/// the agent runs on that holds what the phone sent, on this machine and on
/// a connected device alike.
#[test]
#[ignore = "external lane requires this worktree's CLI binaries (scripts/verify-cargo.sh cli)"]
fn a_phone_s_start_gives_the_agent_its_files_on_a_device_and_here() -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let relay = runtime.block_on(Relay::start());
    Fixture::journey(|fixture| {
        let url = relay.url.clone();
        fixture.local.environment.set("HIDE_RELAY_URL", url);
        // While the device is connected: the restarted core dials it again,
        // and takes no change of its kit until then.
        fixture.agent_ready_on_device("claude-code", ".claude")?;
        fixture.restart_core(|_| Ok(()))?;
        let mut session = runtime.block_on(pair(fixture, &relay))?;
        let own = hide_platform::host::machine_id().map_err(|error| anyhow::anyhow!("{error}"))?;
        for (agent, device, digit) in [
            (&fixture.local, own.as_str(), '1'),
            (&fixture.remote, fixture::DEVICE, '2'),
        ] {
            let before = fixture::ready_panes(&agent.environment.home)?;
            // Past one chunk, so its order counts.
            let photo: Vec<u8> = (0..30_000_u32).map(|at| (at % 251) as u8).collect();
            let sheet = format!("{device},1\n").into_bytes();
            let files = [("화면 1.png", photo), ("sheet.csv", sheet)];
            let stages: Vec<String> = (0..files.len())
                .map(|at| format!("{digit}{at}234567-0123-4123-8123-0123456789ab"))
                .collect();
            // As long as a phone may write, so the paths come on top of it.
            let words: String = "이 화면처럼 정산표를 보여 줘.\n칸 이름은 그대로. "
                .chars()
                .cycle()
                .take(3_999)
                .chain(['.'])
                .collect();
            runtime.block_on(async {
                for (stage, (name, bytes)) in stages.iter().zip(&files) {
                    upload(&mut session, stage, name, bytes).await?;
                }
                send_phone(
                    &mut session.phone,
                    json!({"type": "start_sheet", "open": true}),
                )
                .await;
                let listed = |frame: &Value| {
                    frame["targets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|target| target["device_id"] == device && target["connected"] == true)
                        .cloned()
                };
                let catalog = session
                    .until(|frame| frame["type"] == "start_catalog" && listed(frame).is_some())
                    .await?;
                let target = listed(&catalog).context("the machine's project")?;
                ensure!(target["files"] == true, "{target}");
                let start = json!({
                    "type": "start_agent", "request_id": format!("start-{digit}"), "text": words,
                    "target": target["id"], "kind": "claude", "stages": stages,
                });
                send_phone(&mut session.phone, start).await;
                let answer = session
                    .until(|frame| frame["type"] == "start_result")
                    .await?;
                ensure!(answer["ok"] == true, "{answer}");
                Ok(())
            })?;
            let pane = wait_for("the started agent's pane", || {
                Ok(fixture::ready_panes(&agent.environment.home)?
                    .into_iter()
                    .find(|pane| !before.contains(pane)))
            })?;
            let argv = fixture::started_with(&agent.environment.home, &pane)?
                .context("the stand-in's arguments")?;
            let given = argv.last().context("a first instruction")?;
            let quoted = given
                .strip_suffix(&words)
                .with_context(|| format!("the words are not last: {argv:?}"))?;
            let paths: Vec<&str> = quoted
                .split('"')
                .filter(|part| !part.trim().is_empty())
                .collect();
            ensure!(paths.len() == files.len(), "{given}");
            for (path, (name, bytes)) in paths.iter().zip(&files) {
                ensure!(
                    &std::fs::read(path).with_context(|| format!("{name} at {path}"))? == bytes,
                    "{path} holds other bytes than {name}"
                );
            }
        }
        Ok(())
    })
}
