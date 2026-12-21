//! How Hide reads what Desk's agent asks: the agents' own request shapes,
//! the card they become, and the `hide` line Hide answers itself under
//! 매번 물어보기 (PRD Desk D-92).

use super::*;
use serde_json::json;

const HIDE: &str = "/Applications/hide.app/Contents/Resources/hide";
const WORK: &str = "/state/desk/work";
/// Its first folder is longer than one letter: Windows reads `/r` as Git
/// Bash's mount of drive R.
const PROJECT: &str = "/repo/herdr-ide";

fn place() -> Place<'static> {
    Place {
        hide: Path::new(HIDE),
        cwd: WORK,
        home: Some("/home/u"),
    }
}

fn is_hide_line(line: &str) -> bool {
    hide_line(line, &place())
}

const POSIX: &[Syntax] = &[Syntax::Posix];
/// What Windows reads a line in, checked on every system.
const WINDOWS: &[Syntax] = &[Syntax::Posix, Syntax::PowerShell];

#[test]
fn a_line_of_hide_commands_only_is_hide_s_to_answer() {
    // `hide` commands joined, piped into each other and redirected nowhere,
    // in both shells Windows may run.
    for line in [
        "hide task show agent-18399",
        "hide agent list; hide ps",
        "hide agent list && hide ps || hide inbox",
        "hide agent read agent-18238 --lines 80 2>&1",
        "hide mission show mission-1 >/dev/null",
        "hide agent archive agent-3",
        &format!("{HIDE} inbox"),
        "hide letter send a --intent i --body 'use `hide task` here'",
    ] {
        assert!(hide_line_in(line, &place(), POSIX), "{line}");
        assert!(hide_line_in(line, &place(), WINDOWS), "{line}");
    }
    // A letter's body from a heredoc that substitutes nothing, which only
    // a POSIX shell reads: PowerShell has no heredoc, so on Windows the
    // agent asks.
    let heredoc =
        "hide letter send a --intent i --body-file - <<'EOF'\nrun `cargo test` first\nEOF";
    assert!(hide_line_in(heredoc, &place(), POSIX));
    assert!(!hide_line_in(heredoc, &place(), WINDOWS));
}

#[test]
fn a_line_that_runs_anything_but_hide_or_touches_a_file_is_the_agent_s_to_ask() {
    for line in [
        // Another program beside `hide`, a reader included.
        "hide ps | head -c 3000",
        "hide agent list | jq -r '.value.items[]'",
        "hide agent list; echo ---; hide ps",
        "hide mission show mission-1 >/dev/null || true",
        "hide agent list; touch x",
        "hide agent list | sh",
        "hide agent list | xargs rm",
        "env hide agent list",
        // A file written or read.
        "hide agent list > agents.json",
        "hide ps >& out.txt",
        "hide ps; hide inbox >& ~/.zshenv",
        "hide ps &> out.txt",
        "hide ps; hide inbox >>& tr",
        "hide ps >>&! out.txt",
        "hide ps 3>& out.txt",
        "hide ps >&2-",
        "hide ps >& $x",
        "hide ps >&$x",
        "hide ps &>! /dev/null",
        "hide ps &>| out.txt",
        // The file can be Desk's own `hide`, which the line would overwrite.
        "hide ps >>& hide",
        "hide ps >>&| hide",
        "hide ps &>>| hide",
        "hide ps >>| hide",
        "hide ps >! hide",
        &format!("hide ps &>| {HIDE}"),
        &format!("hide ps >>& {HIDE}"),
        "hide ps 2>&1-",
        // A redirection with no word after it, which the shell refuses.
        "hide ps >",
        "hide ps >> &",
        "hide ps > ; hide inbox",
        "hide letter send a --body-file - < notes.md",
        // A substitution, a backquote, a heredoc that substitutes.
        "hide letter send a --body \"$(cat notes.md)\"",
        "hide letter send a --intent i --body \"$(cat <<'EOF'\nhi\nEOF\n)\"",
        "hide letter send a --body \"`touch y`\"",
        "hide letter send a --body-file - <<EOF\n$(touch y)\nEOF",
        // Another `hide`, a variable before it, a function, a compound.
        "PATH=/tmp hide agent list",
        "/tmp/hide agent list",
        "./hide agent list",
        "hide() { touch x; }; hide agent list",
        "if true; then hide ps; fi",
        // Nothing of Hide's runs.
        "echo hi",
        "",
    ] {
        assert!(!is_hide_line(line), "{line}");
    }
    // `hide.exe` and another case are `hide` only where the system finds a
    // program so.
    assert_eq!(is_hide_line("hide.exe ps"), cfg!(windows));
    assert_eq!(is_hide_line("HIDE ps"), cfg!(windows));
}

/// Every retired spelling of the one table (`hide_shell::retired`) counts
/// as the command it is now: a session file keeps the spelling a call ran
/// with for good.
#[test]
fn a_retired_spelling_counts_as_the_command_it_is_now() {
    let tails = [
        "show",
        "list",
        "send agent-3 --intent k --body hi",
        "spawn --name a --intent k",
    ];
    let mut counted = 0;
    for row in hide_shell::retired::TABLE.commands {
        for tail in tails {
            let now = hide_step(&format!("hide {} {tail}", row.now.join(" ")));
            counted += usize::from(now != Step::Other);
            let old = format!("hide {} {tail}", row.old.join(" "));
            assert_eq!(hide_step(&old), now, "{old}");
        }
    }
    assert!(counted > 0, "no retired spelling names a step Desk counts");
    assert_eq!(hide_step("hide plan show"), Step::Sessions);
    assert_eq!(hide_step("hide view status view-2"), Step::Sessions);
    assert_eq!(hide_step("hide view show view-2"), Step::Sessions);
    // `--machine` is `--device`, and `access` is `bot`, read the same way.
    for (old, now) in [
        (
            "hide agent list --machine m1",
            "hide agent list --device m1",
        ),
        (
            "hide agent spawn --machine m1 --name a --intent k",
            "hide agent spawn --device m1 --name a --intent k",
        ),
        ("hide access list", "hide bot list"),
    ] {
        assert_eq!(hide_step(old), hide_step(now), "{old}");
    }
    assert_eq!(hide_step("hide agent list --machine m1"), Step::Sessions);
    assert_eq!(
        hide_step("hide agent spawn --machine m1 --name a"),
        Step::Start
    );
}

#[test]
fn a_turns_tool_calls_count_as_sessions_read_letters_and_starts() {
    let run = |command: &str| step(&json!({"kind": "execute", "rawInput": {"command": command}}));
    assert_eq!(run("hide agent show agent-3"), Step::Sessions);
    assert_eq!(run("hide ps && hide agent list"), Step::Sessions);
    assert_eq!(run("hide thread read '#12' --before 40"), Step::Sessions);
    assert_eq!(run("hide thread list"), Step::Sessions);
    assert_eq!(run("hide thread search 결제"), Step::Sessions);
    assert_eq!(
        run("hide letter send agent-3 --intent k --body hi"),
        Step::Letter
    );
    assert_eq!(
        run("hide letter reply letter-3 --intent k --body hi"),
        Step::Letter
    );
    assert_eq!(run("hide letter show letter-3"), Step::Sessions);
    // The spelling letters had before `hide letter`, which session files
    // keep for good.
    assert_eq!(
        run("hide request send agent-3 --intent k --body hi"),
        Step::Letter
    );
    assert_eq!(run("hide request show letter-3"), Step::Sessions);
    assert_eq!(run("hide agent spawn --name a --intent k"), Step::Start);
    assert_eq!(run("hide agent archive agent-3"), Step::Other);
    assert_eq!(run("ls -la"), Step::Other);
    assert_eq!(
        step(&json!({"kind": "read", "locations": [{"path": "/a"}]})),
        Step::Files
    );
}

/// claude-agent-acp 0.99.1's options for a Bash call (`withOptionalUpdate`
/// in its `permissions/options/shared.js`), in its order.
fn claude_options() -> Value {
    json!([
        {"optionId": "allow-once", "name": "Yes", "kind": "allow_once"},
        {"optionId": "allow-with-updates", "name": "Yes, and don't ask again for npm run commands", "kind": "allow_always"},
        {"optionId": "reject", "name": "No", "kind": "reject_once"}
    ])
}

#[test]
fn a_request_keeps_the_agent_s_options_as_it_names_them_in_its_order() {
    let request = read_request(
        &json!({"toolCall": {"toolCallId": "t1", "kind": "execute", "title": "npm run build",
            "rawInput": {"command": "npm run build", "description": "Build the web"}},
            "options": claude_options()}),
        None,
    );
    assert_eq!(
        request.choices,
        [
            Choice {
                id: "allow-once".into(),
                kind: ChoiceKind::AllowOnce,
                name: "Yes".into()
            },
            Choice {
                id: "allow-with-updates".into(),
                kind: ChoiceKind::AllowAlways,
                name: "Yes, and don't ask again for npm run commands".into()
            },
            Choice {
                id: "reject".into(),
                kind: ChoiceKind::RejectOnce,
                name: "No".into()
            },
        ]
    );
    assert_eq!(allow_once(&request.choices), Some("allow-once"));
    let card = card(&request.action, &place());
    assert_eq!(
        (
            card.kind,
            card.command.as_str(),
            card.folder.as_deref(),
            card.reason.as_deref()
        ),
        (
            CardKind::Command,
            "npm run build",
            Some(WORK),
            Some("Build the web")
        )
    );
    // On the wire, the kind a later agent may add reads as `other`.
    let unknown: Choice =
        serde_json::from_value(json!({"id": "x", "kind": "allow_session", "name": "Session"}))
            .unwrap();
    assert_eq!(unknown.kind, ChoiceKind::Other);
    assert_eq!(
        serde_json::to_value(&request.choices[1]).unwrap(),
        json!({"id": "allow-with-updates", "kind": "allow_always",
            "name": "Yes, and don't ask again for npm run commands"})
    );
}

#[test]
fn claude_s_reads_and_edits_are_read_with_their_files() {
    let read = read_request(
        &json!({"toolCall": {"toolCallId": "t2", "kind": "read", "title": "Read",
            "locations": [{"path": "/r/herdr-ide/README.md"}]}, "options": claude_options()}),
        None,
    );
    assert_eq!(
        read.action,
        Action::Read {
            what: "/r/herdr-ide/README.md".into()
        }
    );
    let edit = read_request(
        &json!({"toolCall": {"toolCallId": "t3", "kind": "edit", "title": "Edit",
            "rawInput": {"file_path": "/r/web/src/PaneHeader.tsx"}},
            "options": claude_options()}),
        None,
    );
    let card = card(&edit.action, &place());
    assert_eq!(card.kind, CardKind::Edit);
    assert_eq!(card.command, "/r/web/src/PaneHeader.tsx");
}

#[test]
fn codex_s_request_is_read_with_the_call_it_announced() {
    // codex-acp 2.3 sent the request with only the id and the kind.
    let announced = json!({"sessionUpdate": "tool_call", "toolCallId": "exec-1",
        "kind": "execute", "title": "touch x",
        "rawInput": {"command": ["/bin/zsh", "-lc", "touch x"], "cwd": PROJECT}});
    let request = read_request(
        &json!({"toolCall": {"toolCallId": "exec-1", "kind": "execute", "status": "pending"},
            "options": [{"optionId": "allow_once", "kind": "allow_once"},
                        {"optionId": "cancel", "kind": "reject_once"}]}),
        Some(&announced),
    );
    let card = card(&request.action, &place());
    assert_eq!(card.command, "touch x");
    assert_eq!(card.folder.as_deref(), Some(PROJECT));
    assert_eq!(allow_once(&request.choices), Some("allow_once"));
}

#[test]
fn a_request_hide_can_tell_little_of_is_still_a_card_named_as_the_agent_named_it() {
    let bare = read_request(
        &json!({"toolCall": {"toolCallId": "exec-2", "kind": "execute", "title": "Run command"},
            "options": claude_options()}),
        None,
    );
    assert_eq!(
        bare.action,
        Action::Other {
            title: "Run command".into(),
            reason: None
        }
    );
    let untitled = read_request(
        &json!({"toolCall": {"toolCallId": "t", "kind": "fetch"},
            "options": [{"optionId": "always", "kind": "allow_always"}]}),
        None,
    );
    assert_eq!(card(&untitled.action, &place()).command, "fetch");
    // No allowance for this one call: under 전부 허용 the operator chooses.
    assert_eq!(allow_once(&untitled.choices), None);
}

#[test]
fn each_agent_s_own_request_for_a_command_or_an_edit_becomes_a_card() {
    // The requests ACP adapters sent for `touch x` and for writing
    // notes.txt, measured on 2026-10-31 (omp 18.7.0, agy 1.4.12, and an
    // adapter that adds the folder it runs in).
    let options = json!([{"optionId": "once", "kind": "allow_once"},
                         {"optionId": "reject", "kind": "reject_once"}]);
    let card_of = |call: Value| {
        let request = read_request(&json!({"toolCall": call, "options": options.clone()}), None);
        card(&request.action, &place())
    };
    for raw in [
        json!({"command": "touch x", "cwd": "/r"}),
        json!({"command": "touch x"}),
        json!({"CommandLine": "touch x", "IsDaemon": false}),
    ] {
        let card = card_of(
            json!({"toolCallId": "c1", "kind": "execute", "title": "touch x", "rawInput": raw}),
        );
        assert_eq!(
            (card.kind, card.command.as_str()),
            (CardKind::Command, "touch x")
        );
    }
    let card = card_of(
        json!({"toolCallId": "e1", "kind": "edit", "title": "notes.txt",
        "locations": [{"path": "/r/notes.txt"}], "rawInput": {"Path": "/r/notes.txt"}}),
    );
    assert_eq!(
        (card.kind, card.command.as_str()),
        (CardKind::Edit, "/r/notes.txt")
    );
}

#[test]
fn every_card_names_its_folder() {
    let named = card(
        &Action::Command {
            command: "rm -rf /tmp/x".into(),
            folder: Some(PROJECT.into()),
            reason: None,
        },
        &place(),
    );
    assert_eq!(named.folder.as_deref(), Some(PROJECT));

    let edit = |paths: &[&str]| {
        card(
            &Action::Edit {
                paths: paths.iter().map(|path| (*path).to_owned()).collect(),
                reason: None,
            },
            &place(),
        )
        .folder
    };
    assert_eq!(
        edit(&["/repo/herdr-ide/web/a.ts", "/repo/herdr-ide/web/src/b.ts"]).as_deref(),
        Some("/repo/herdr-ide/web")
    );
    assert_eq!(edit(&["notes.md"]).as_deref(), Some(WORK));
    assert_eq!(edit(&["/one/x", "/two/y"]).as_deref(), Some("/"));
    // A Windows drive's root, read by the wire's spelling on every system.
    assert_eq!(edit(&["C:/a/x", "C:/b/y"]).as_deref(), Some("C:/"));
    assert_eq!(edit(&["C:/a/x", "D:/a/y"]), None);
    // A path Hide cannot name leaves the folder out rather than guess.
    assert_eq!(edit(&["$HOME/x"]), None);

    let read = card(
        &Action::Read {
            what: "src/lib.rs".into(),
        },
        &place(),
    );
    assert_eq!(read.folder.as_deref(), Some(WORK));
}

#[test]
fn a_request_keeps_at_most_its_first_options_each_named_within_its_cap() {
    let mut options: Vec<Value> = (0..12)
        .map(
            |n| json!({"optionId": format!("o{n}"), "kind": "allow_once", "name": "é".repeat(400)}),
        )
        .collect();
    // An id too long to send back whole is left out, not cut.
    options.insert(
        1,
        json!({"optionId": "x".repeat(MAX_OPTION_ID_BYTES + 1), "kind": "reject_once"}),
    );
    let request = read_request(
        &json!({"toolCall": {"toolCallId": "t", "kind": "execute", "title": "ls"}, "options": options}),
        None,
    );
    assert_eq!(request.choices.len(), MAX_OPTIONS);
    assert_eq!(request.choices[0].id, "o0");
    assert_eq!(request.choices[1].id, "o1");
    assert!(
        request
            .choices
            .iter()
            .all(|choice| choice.name.len() <= MAX_OPTION_NAME_BYTES)
    );
    assert!(request.choices[0].name.chars().all(|c| c == 'é'));
}

fn command(line: &str, folder: Option<&str>) -> Action {
    Action::Command {
        command: line.to_owned(),
        folder: folder.map(str::to_owned),
        reason: None,
    }
}

/// D2: a `hide wait run` line is the agent's card under 매번 물어보기, with
/// its command whole; any other `hide` line Hide still answers itself.
#[test]
fn a_hide_wait_run_line_is_asked_with_its_command_whole() {
    let (card, answered) = ask(
        &command(
            "hide wait run 'test -f done && make check' --every 30s",
            None,
        ),
        &place(),
    );
    assert!(!answered);
    assert_eq!(card.runs, ["test -f done && make check"]);
    assert_eq!(
        card.command,
        "hide wait run 'test -f done && make check' --every 30s"
    );
    assert_eq!(card.folder.as_deref(), Some(WORK));
    let (card, answered) = ask(
        &command("hide wait list; hide wait memory 4GB", None),
        &place(),
    );
    assert!(answered && card.runs.is_empty() && card.plan_runs.is_empty());
    // Beside another `hide` command it is asked too.
    let (_, answered) = ask(&command("hide ps && hide wait run \"ls\"", None), &place());
    assert!(!answered);
}

/// Round-3 decision 5 (mission-169): a bot automation made or edited with a
/// check command (`--wait-run`) is asked as a `hide wait run` is, with the
/// command whole, in each shell's quoting the system may run; one with a
/// schedule or another wait, and a draft, which makes nothing, are answered.
#[test]
fn an_automation_with_a_check_command_is_asked_as_a_wait_run_is() {
    for (line, check) in [
        (
            "hide automation add --name q --brief 'look' --bot creator --wait-run 'node check-inflearn.js' --every 30m --repeat",
            "node check-inflearn.js",
        ),
        (
            "hide automation edit q --wait-run \"test -f done && make check\"",
            "test -f done && make check",
        ),
        (
            "hide automation add --name q --brief b --bot hobot --wait-run 'if (Test-Path done) { exit 0 } else { exit 1 }'",
            "if (Test-Path done) { exit 0 } else { exit 1 }",
        ),
    ] {
        let (card, answered) = ask(&command(line, None), &place());
        assert!(!answered, "{line}");
        assert_eq!(card.runs, [check], "{line}");
        assert_eq!(card.folder.as_deref(), Some(WORK));
    }
    // A `--wait-run` that is another option's value only asks more.
    let (card, answered) = ask(
        &command(
            "hide automation add --name q --brief --wait-run --bot hobot --wait-run true",
            None,
        ),
        &place(),
    );
    assert!(
        !answered && card.runs.contains(&"true".to_owned()),
        "{card:?}"
    );
    // Windows reads the line in both shells' syntax on every system here: a
    // check command PowerShell quotes with its backtick is read whole.
    let windows = hide_runs_in(
        "hide automation edit q --wait-run \"if (Test-Path done) { Write-Output `\"ok`\" }\"",
        WORK,
        &place(),
        WINDOWS,
    )
    .unwrap();
    assert!(
        windows
            .here
            .contains(&"if (Test-Path done) { Write-Output \"ok\" }".to_owned()),
        "{windows:?}"
    );
    for line in [
        "hide automation add --name q --brief b --bot hobot --schedule 'daily 09:00'",
        "hide automation add --name q --brief b --bot hobot --wait-pr 4139 --ci --repeat",
        "hide automation edit q --wait-mission mission-170 --node core",
        "hide automation draft --name q --brief b --bot hobot --wait-run 'node check.js'",
    ] {
        let (card, answered) = ask(&command(line, None), &place());
        assert!(answered && card.runs.is_empty(), "{line}");
    }
}

/// D3: a `hide mission plan` whose plan holds a run wait is asked, with each
/// run command whole, whether the plan is inline or a file read from the
/// line's folder; a plan with no run wait is answered; a plan that cannot be
/// read or parsed is asked.
#[test]
fn a_plan_with_a_run_wait_is_asked_and_one_it_cannot_read_too() {
    let plan = r#"{"nodes":[{"key":"a","title":"A","kind":"code"},{"key":"w","title":"W","kind":"wait","wait":{"run":"curl -sf http://localhost:8080/health","every":"30s"}},{"key":"x","title":"X","kind":"wait","wait":{"run":"test -f /tmp/x"}}]}"#;
    let (card, answered) = ask(
        &command(&format!("hide mission plan --inline '{plan}'"), None),
        &place(),
    );
    assert!(!answered);
    // A plan's runs run in the mission's checkout, which the line does not name.
    assert_eq!(
        card.plan_runs,
        ["curl -sf http://localhost:8080/health", "test -f /tmp/x"]
    );
    assert!(card.runs.is_empty());

    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("plan.json"), plan).unwrap();
    let wire = hide_platform::path::to_wire_lossy(folder.path());
    let (card, answered) = ask(
        &command("hide mission plan --file plan.json", Some(&wire)),
        &place(),
    );
    assert!(!answered);
    assert_eq!(card.plan_runs.len(), 2, "{card:?}");

    let quiet = r#"{"nodes":[{"key":"w","title":"W","kind":"wait","wait":{"pr":12}}]}"#;
    std::fs::write(folder.path().join("quiet.json"), quiet).unwrap();
    for line in [
        format!("hide mission plan --inline '{quiet}'"),
        "hide mission plan --file quiet.json".to_owned(),
    ] {
        let (card, answered) = ask(&command(&line, Some(&wire)), &place());
        assert!(answered && card.plan_runs.is_empty(), "{line}");
    }

    std::fs::write(folder.path().join("broken.json"), "{nodes").unwrap();
    for line in [
        "hide mission plan --file missing.json",
        "hide mission plan --file broken.json",
        "hide mission plan --inline '{not json'",
    ] {
        let (card, answered) = ask(&command(line, Some(&wire)), &place());
        assert!(!answered && card.plan_runs.is_empty(), "{line}");
    }

    // A plan "file" that is not a regular file is asked at once, never
    // opened: a FIFO with no writer would hold the card back for ever.
    #[cfg(unix)]
    {
        let made = std::process::Command::new("mkfifo")
            .arg(folder.path().join("plan.fifo"))
            .status()
            .unwrap();
        assert!(made.success());
        let (answered_in, answer) = std::sync::mpsc::channel();
        let line = command("hide mission plan --file plan.fifo", Some(&wire));
        std::thread::spawn(move || {
            let _ = answered_in.send(ask(&line, &place()));
        });
        let (card, answered) = answer
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the card is not held by the FIFO");
        assert!(!answered && card.plan_runs.is_empty());
    }
}

/// What codex-acp 2.5.0 asks for a line Codex runs (`stripShellPrefix`).
fn cut(line: &str) -> &str {
    let rest = line.strip_prefix("/bin/zsh -lc ").unwrap_or(line);
    rest.strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(rest)
}

/// The system shell whose line codex-acp passes whole.
fn whole_shell() -> [String; 2] {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap();
        [
            format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"),
            "-Command".into(),
        ]
    } else {
        ["/usr/bin/bash".into(), "-lc".into()]
    }
}

/// `script` as Codex's bot asks for it: from `/bin/zsh`, cut, and from a
/// shell whose path stays on.
fn asked_as(script: &str) -> [String; 2] {
    let [shell, flag] = whole_shell();
    [
        cut(&format!(
            "/bin/zsh -lc {}",
            shlex::try_quote(script).unwrap()
        ))
        .to_owned(),
        shlex::try_join([shell.as_str(), flag.as_str(), script]).unwrap(),
    ]
}

/// The card of a command `adapter`'s agent asks for as `text`, and whether
/// Hide answers it itself.
fn asked_by(adapter: AdapterId, text: &str) -> (Card, bool) {
    let params = json!({"toolCall": {"toolCallId": "exec-1", "kind": "execute",
        "rawInput": {"command": text, "cwd": "/r"}}, "options": []});
    read_request(&params, None).run_by(adapter).ask(&place())
}

#[test]
fn a_hide_line_codex_runs_in_its_shell_is_hide_s_to_answer_however_it_is_quoted() {
    for script in [
        "hide ps",
        "hide thread call b2 --body '금요일 출시가 괜찮은지 봐 주세요.' --intent k",
        r#"hide thread call b2 --body "금요일 출시가 괜찮은지 봐 주세요." --intent k"#,
        "hide thread call b2 --body '첫 줄이에요.\n둘째 줄이에요.' --intent k",
        r#"hide thread call b2 --body '"빠르다"는 말을 써도 돼요?' --intent k"#,
        r#"hide thread call b2 --body "it's fine; ship && rest" --intent k"#,
        "hide thread call b2 --body 'a!b' --intent 'k'",
        "hide ps && hide inbox",
    ] {
        for text in asked_as(script) {
            let (card, answered) = asked_by(AdapterId::CODEX, &text);
            assert!(answered, "{text}");
            assert_eq!(card.command, script);
        }
    }
}

#[test]
fn a_wrapped_line_that_does_more_than_hide_stays_the_operator_s() {
    for script in [
        // A second program, however it is joined, and after a body that
        // closes early.
        "hide letter send a --body 'x'; touch y",
        "hide letter send a --body 'x' && touch y",
        "hide letter send a --body 'x' || touch y",
        "hide letter send a --body 'x' | sh",
        "hide letter send a --body 'x'\ntouch y",
        "hide letter send a --body 'it's done; touch y; echo '",
        // What the shell runs inside a double-quoted body.
        r#"hide letter send a --body "it's $(touch y)""#,
        "hide letter send a --body \"it's `touch y`\"",
        // A file written, and another program of a like name.
        "hide letter show 'x' > out.txt",
        "/tmp/hide letter show 'x'",
        "./hide letter show 'x'",
        "hidex letter show 'x'",
        "'hide ps'",
        r#""hide ps""#,
        // A second shell inside the first.
        "/bin/zsh -lc 'hide ps'",
        r#"/bin/zsh -lc "hide show 'x'""#,
        r#"zsh -lc "hide ps""#,
        "/usr/bin/bash -lc 'hide ps'",
        r#"/usr/bin/bash -lc "hide show 'x'""#,
    ] {
        for text in asked_as(script) {
            let (card, answered) = asked_by(AdapterId::CODEX, &text);
            assert!(!answered, "{text}");
            assert_eq!(card.command, script);
        }
    }
    // A command line the agent would have Hide run is asked, and shown.
    let run = || vec!["touch y".to_owned()];
    for (script, runs, plan_runs) in [
        ("hide wait run 'touch y'", run(), vec![]),
        (
            "hide automation add --name 'x' --wait-run 'touch y'",
            run(),
            vec![],
        ),
        ("hide automation edit 1 --wait-run 'touch y'", run(), vec![]),
        (
            r#"hide mission plan --inline '{"nodes":[{"wait":{"run":"touch y"}}]}'"#,
            vec![],
            run(),
        ),
    ] {
        for text in asked_as(script) {
            let (card, answered) = asked_by(AdapterId::CODEX, &text);
            assert!(!answered, "{text}");
            assert_eq!(
                (card.runs, card.plan_runs),
                (runs.clone(), plan_runs.clone())
            );
        }
    }
}

/// The model may name the shell, only Codex's adapter cuts one, and a text
/// Codex would not have joined that way is no script Hide knows.
#[test]
fn a_shell_or_a_quoting_hide_does_not_know_is_the_operator_s() {
    for text in [
        "/tmp/zsh -lc \"hide show 'x'\"",
        "/usr/bin/../../tmp/zsh -lc \"hide show 'x'\"",
        "/usr/bin/env -lc \"hide show 'x'\"",
        "/usr/bin/bash -xc \"hide show 'x'\"",
        "/usr/bin/bash -lc \"hide show 'x'\" y",
        r#""C:\\Windows\\System32\\cmd.exe" /c "hide show 'x'""#,
        r#""C:\\Users\\u\\powershell.exe" -Command "hide show 'x'""#,
        "hide show 'x'",
        "'hide' show x",
        "\"hide show 'x'",
    ] {
        assert!(!asked_by(AdapterId::CODEX, text).1, "{text}");
    }
    // `/bin/zsh -lc '/usr/bin/bash -lc hide'` and `/usr/bin/bash -lc hide`
    // are asked for in one text.
    #[cfg(unix)]
    assert!(!asked_by(AdapterId::CODEX, "/usr/bin/bash -lc hide").1);
    assert!(!asked_by(AdapterId::CLAUDE, "\"hide show 'x'\"").1);
    assert!(asked_by(AdapterId::CLAUDE, "hide show 'x'").1);
}

/// A later adapter, or a Codex that joins otherwise, may send the script as
/// it is: a quoting of its own never hides a second command from the
/// operator.
#[test]
fn a_script_sent_as_it_is_is_read_as_it_is_or_asked() {
    for text in [
        // zsh runs `touch y` in each, and a pair of quotes put around the
        // text would hide it.
        r#"hide !'"';touch y;: '"'!"#,
        r#"hide $a'"';touch y;: '"'$b"#,
        "hide show 'x'; touch y; hide show 'x'",
        "hide show x; touch y",
        "hide show \"x\" && touch y",
        "hide show `touch y`",
    ] {
        let (card, answered) = asked_by(AdapterId::CODEX, text);
        assert!(!answered, "{text}");
        assert_eq!(card.command, text);
    }
    assert!(asked_by(AdapterId::CODEX, "hide show \"x\" && hide ps").1);
    // The join of a script whose cut took a quote from each end's piece.
    let [cut_twice, _] = asked_as("hide a! 'b' c!");
    assert!(!asked_by(AdapterId::CODEX, &cut_twice).1, "{cut_twice}");
}

/// The rule itself: of a line sent as it is, Hide accepts nothing but that
/// very line, whatever quotes stand in it.
#[test]
fn a_raw_line_is_accepted_only_as_the_line_the_shell_would_run() {
    let pieces = ["!", "$a", " ", "'x'", "'\"'", "\"'\"", "\\", ";touch y;"];
    let mut lines = vec![String::from("hide ")];
    let mut from = 0;
    for _ in 0..5 {
        let to = lines.len();
        for at in from..to {
            for piece in pieces {
                lines.push(format!("{}{piece}", lines[at]));
            }
        }
        from = to;
    }
    for line in &lines {
        let (card, answered) = asked_by(AdapterId::CODEX, line);
        assert_eq!(card.command, line.trim());
        assert!(!answered || is_hide_line(line), "{line}");
    }
}

/// The words Codex starts, as codex-acp 2.3 announced them, name the script
/// already: nothing more comes off it.
#[test]
fn a_command_given_as_words_is_unwrapped_once() {
    let asked = |script: &str| {
        let params = json!({"toolCall": {"toolCallId": "exec-1", "kind": "execute",
            "rawInput": {"command": ["/bin/zsh", "-lc", script], "cwd": "/r"}}, "options": []});
        read_request(&params, None)
            .run_by(AdapterId::CODEX)
            .ask(&place())
    };
    assert!(asked("hide show 'x'").1);
    for script in [
        "hide show 'x'; touch y",
        "\"hide show 'x'\"",
        "/usr/bin/bash -lc \"hide show 'x'\"",
    ] {
        let (card, answered) = asked(script);
        assert!(!answered, "{script}");
        assert_eq!(card.command, script);
    }
}

/// PowerShell's own flags: only the two Codex starts it with name a script.
#[cfg(windows)]
#[test]
fn only_the_flags_codex_starts_powershell_with_come_off() {
    let [shell, _] = whole_shell();
    let asked = |given: &[&str]| {
        let words = [shell.as_str()].into_iter().chain(given.iter().copied());
        asked_by(AdapterId::CODEX, &shlex::try_join(words).unwrap()).1
    };
    let script = "hide show 'x'";
    assert!(asked(&["-Command", script]));
    assert!(asked(&["-NoProfile", "-Command", script]));
    for given in [
        vec!["-EncodedCommand", script],
        vec!["-File", script],
        vec!["-Command", script, "y"],
        vec!["-Command", "touch y", script],
        vec!["-NoProfile", script],
    ] {
        assert!(!asked(&given), "{given:?}");
    }
}

/// The lines Codex 0.165.0 ran on macOS for scripts of every quoting, as it
/// named them (2026-12-21, its own `item/started`).
#[test]
fn the_lines_codex_named_read_as_the_scripts_it_was_given() {
    for (line, script) in [
        (r#"/bin/zsh -lc "hide a 'b'""#, "hide a 'b'"),
        (r#"/bin/zsh -lc 'hide a "b"'"#, r#"hide a "b""#),
        (
            r#"/bin/zsh -lc "hide a 'b' \""'$HOME"'"#,
            r#"hide a 'b' "$HOME""#,
        ),
        (
            r#"/bin/zsh -lc "hide a \"it's "'`id`"'"#,
            r#"hide a "it's `id`""#,
        ),
        (
            r#"/bin/zsh -lc "'hide' a "'$HOME '"'b'""#,
            "'hide' a $HOME 'b'",
        ),
        ("/bin/zsh -lc \"hide 'one\ntwo'\"", "hide 'one\ntwo'"),
        (
            r#"/bin/zsh -lc "hide 'a"'!b'"' \"c\"""#,
            r#"hide 'a!b' "c""#,
        ),
        (r#"/bin/zsh -lc "hide 'back\\slash'""#, r"hide 'back\slash'"),
    ] {
        assert_eq!(asked_by(AdapterId::CODEX, cut(line)).0.command, script);
    }
}
