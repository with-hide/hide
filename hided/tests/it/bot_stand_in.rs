//! The agent of the bots `bot_at_work.rs` puts to work: this test binary under
//! another name. It is a module of its own because a run that asks for that
//! module's ignored tests by name takes a module of ignored tests alone
//! (docs/testing/flaky.md, The repeat lane).

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The stand-in agent's program and its definition's id: this test binary
/// under another name, which says that it is the agent.
pub(crate) const AGENT: &str = "bot-stand-in";

/// The agent: speaks ACP over its standard streams. As it is given a turn it
/// says `half `, runs the command lines of `ask-hide` with the `hide` on its
/// PATH each time that file comes, and says `and whole` once `finish` is there.
/// Beside itself it writes its pid (`pid`), each prompt it got (`prompted`) and
/// what `hide` answered (`hide-said`). Under the test binary's own name it
/// returns at once.
#[test]
#[allow(clippy::disallowed_methods)] // the agent works until the test says its turn is over
fn agent() {
    let at = std::env::current_exe().unwrap();
    if at.file_stem() != Some(AGENT.as_ref()) {
        return;
    }
    let folder = at.parent().unwrap();
    std::fs::write(folder.join("pid"), std::process::id().to_string()).unwrap();
    let says = |text: &str| {
        json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1",
            "update": {"sessionUpdate": "agent_message_chunk", "messageId": "m",
                "content": {"type": "text", "text": text}}}})
    };
    let send = |value: Value| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{value}").unwrap();
        out.flush().unwrap();
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(message) = serde_json::from_str::<Value>(&line.unwrap()) else {
            continue;
        };
        let id = message["id"].clone();
        let result = match message["method"].as_str() {
            Some("initialize") => {
                json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true}})
            }
            Some("session/new") => json!({"sessionId": "s1"}),
            Some("session/load") => {
                std::fs::write(folder.join("loaded"), "").unwrap();
                json!({})
            }
            Some("session/prompt") => {
                send(says("half "));
                let mut prompts = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(folder.join("prompted"))
                    .unwrap();
                writeln!(prompts, "{id}").unwrap();
                let until = Instant::now() + Duration::from_secs(120);
                while !folder.join("finish").exists() && Instant::now() < until {
                    if std::fs::remove_file(folder.join("ask-hide")).is_ok() {
                        let said = std::process::Command::new("hide")
                            .args(["thread", "list", "--json"])
                            .output()
                            .unwrap();
                        let part = folder.join("hide-said.part");
                        std::fs::write(&part, [said.stdout, said.stderr].concat()).unwrap();
                        std::fs::rename(part, folder.join("hide-said")).unwrap();
                    }
                    std::thread::sleep(Duration::from_millis(50)); // wait-ok: the test writes the file that ends the turn
                }
                send(says("and whole"));
                json!({"stopReason": "end_turn"})
            }
            _ => json!({}),
        };
        if !id.is_null() {
            send(json!({"jsonrpc": "2.0", "id": id, "result": result}));
        }
    }
}

/// Puts the agent on the account's search under `home` with the definition
/// file that adds it; its folder.
pub(crate) fn install(home: &Path) -> PathBuf {
    let bin = home.join(".local").join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join(format!("{AGENT}{}", std::env::consts::EXE_SUFFIX));
    let own = std::env::current_exe().unwrap();
    if std::fs::hard_link(&own, &program).is_err() {
        std::fs::copy(&own, &program).unwrap();
    }
    let agents = home.join(".hide").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let definition = format!(
        "schema = 1\nid = \"{AGENT}\"\nname = \"Stand-in\"\nexecutables = [\"{AGENT}\"]\n\
         hooks = \"none\"\n\n[acp]\nrun = [\"{AGENT}\", \"--exact\", \
         \"bot_stand_in::agent\", \"-q\", \"--test-threads=1\"]\n"
    );
    std::fs::write(agents.join(format!("{AGENT}.toml")), definition).unwrap();
    bin
}
