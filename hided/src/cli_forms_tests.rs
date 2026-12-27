//! What `hide browser`, `file`, `diff`, `view`, `links`, `session` and
//! `memory` parse each form of their usage to, pinned from the build before
//! the contract table admitted them (mission-118 node `table`): every line
//! below parsed to the same value on main before the table read these
//! topics, so a table that refuses or changes one of them fails here.

use super::parse_args;

/// `line` as the words a shell passes: split at spaces, a pair of double
/// quotes keeping its spaces.
fn words(line: &str) -> Vec<String> {
    let mut words = vec!["hide".to_owned()];
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ' ' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Each command line, and what it parsed to.
const FORMS: &[(&str, &str)] = &[
    (
        "file open a.md",
        "Ok(WorkspaceAction { action: OpenFile { path: \"a.md\", source: false }, request_id: None, repo: None })",
    ),
    (
        "file open \"./보고서 1.md\"",
        "Ok(WorkspaceAction { action: OpenFile { path: \"./보고서 1.md\", source: false }, request_id: None, repo: None })",
    ),
    (
        "file open a.md --repo /r",
        "Ok(WorkspaceAction { action: OpenFile { path: \"a.md\", source: false }, request_id: None, repo: Some(\"/r\") })",
    ),
    (
        "file open a.md --request-id r1",
        "Ok(WorkspaceAction { action: OpenFile { path: \"a.md\", source: false }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "file open a.md --repo /r --request-id r1",
        "Ok(WorkspaceAction { action: OpenFile { path: \"a.md\", source: false }, request_id: Some(\"r1\"), repo: Some(\"/r\") })",
    ),
    (
        "file open a.md --request-id r1 --repo /r",
        "Ok(WorkspaceAction { action: OpenFile { path: \"a.md\", source: false }, request_id: Some(\"r1\"), repo: Some(\"/r\") })",
    ),
    (
        "file open a.html --source --repo /r",
        "Ok(WorkspaceAction { action: OpenFile { path: \"a.html\", source: true }, request_id: None, repo: Some(\"/r\") })",
    ),
    (
        "file open a.md --beside",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    (
        "file open a.md --repo /r --beside",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    (
        "file open a.md --request-id r1 --beside",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    (
        "diff open a.md",
        "Ok(WorkspaceAction { action: OpenDiff { path: \"a.md\" }, request_id: None, repo: None })",
    ),
    (
        "diff open a.md --repo /r",
        "Ok(WorkspaceAction { action: OpenDiff { path: \"a.md\" }, request_id: None, repo: Some(\"/r\") })",
    ),
    (
        "diff open a.md --request-id r1",
        "Ok(WorkspaceAction { action: OpenDiff { path: \"a.md\" }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "diff open a.md --repo /r --request-id r1",
        "Ok(WorkspaceAction { action: OpenDiff { path: \"a.md\" }, request_id: Some(\"r1\"), repo: Some(\"/r\") })",
    ),
    (
        "diff open a.md --request-id r1 --repo /r",
        "Ok(WorkspaceAction { action: OpenDiff { path: \"a.md\" }, request_id: Some(\"r1\"), repo: Some(\"/r\") })",
    ),
    (
        "diff open a.md --beside",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    (
        "diff open a.md --repo /r --beside",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    ("view list", "Ok(ViewList { session: None })"),
    (
        "view list --session here",
        "Ok(ViewList { session: Some(\"here\") })",
    ),
    (
        "view list --session s1",
        "Ok(ViewList { session: Some(\"s1\") })",
    ),
    ("view show v1", "Ok(ViewStatus { view_id: \"v1\" })"),
    (
        "view select v1",
        "Ok(WorkspaceAction { action: Select { view_id: \"v1\", expected_browser_area: None }, request_id: None, repo: None })",
    ),
    (
        "view select v1 --request-id r1",
        "Ok(WorkspaceAction { action: Select { view_id: \"v1\", expected_browser_area: None }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "view close v1",
        "Ok(WorkspaceAction { action: Close { view_id: \"v1\", expected_browser_area: None }, request_id: None, repo: None })",
    ),
    (
        "view close v1 --request-id r1",
        "Ok(WorkspaceAction { action: Close { view_id: \"v1\", expected_browser_area: None }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "view split v1 --area a1 --edge left",
        "Ok(WorkspaceAction { action: Split { view_id: \"v1\", area_id: \"a1\", edge: Left }, request_id: None, repo: None })",
    ),
    (
        "view split v1 --area a1 --edge right",
        "Ok(WorkspaceAction { action: Split { view_id: \"v1\", area_id: \"a1\", edge: Right }, request_id: None, repo: None })",
    ),
    (
        "view split v1 --area a1 --edge up",
        "Ok(WorkspaceAction { action: Split { view_id: \"v1\", area_id: \"a1\", edge: Up }, request_id: None, repo: None })",
    ),
    (
        "view split v1 --area a1 --edge down --request-id r1",
        "Ok(WorkspaceAction { action: Split { view_id: \"v1\", area_id: \"a1\", edge: Down }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "view split v1 --edge left --area a1",
        "Ok(WorkspaceAction { action: Split { view_id: \"v1\", area_id: \"a1\", edge: Left }, request_id: None, repo: None })",
    ),
    (
        "view split v1 --request-id r1 --edge down --area a1",
        "Ok(WorkspaceAction { action: Split { view_id: \"v1\", area_id: \"a1\", edge: Down }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "view move v1 --area a1 --index 2",
        "Ok(WorkspaceAction { action: Move { view_id: \"v1\", area_id: \"a1\", index: 2 }, request_id: None, repo: None })",
    ),
    (
        "view move v1 --index 0 --area a1",
        "Ok(WorkspaceAction { action: Move { view_id: \"v1\", area_id: \"a1\", index: 0 }, request_id: None, repo: None })",
    ),
    (
        "view move v1 --area a1 --index 2 --request-id r1",
        "Ok(WorkspaceAction { action: Move { view_id: \"v1\", area_id: \"a1\", index: 2 }, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "links pr 12",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: None, repository: None }, all_projects: false }))",
    ),
    (
        "links pr #12",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: Some(\"github\"), repository: None }, all_projects: false }))",
    ),
    (
        "links pr !12",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: Some(\"gitlab\"), repository: None }, all_projects: false }))",
    ),
    (
        "links pr https://github.com/o/r/pull/12",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: Some(\"github\"), repository: Some(\"github.com/o/r\") }, all_projects: false }))",
    ),
    (
        "links pr 12 --all-projects",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: None, repository: None }, all_projects: true }))",
    ),
    (
        "links pr --all-projects 12",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: None, repository: None }, all_projects: true }))",
    ),
    (
        "links --all-projects pr 12",
        "Ok(Links(LinksQuery { target: Pr { number: 12, host: None, repository: None }, all_projects: true }))",
    ),
    (
        "links issue 7",
        "Ok(Links(LinksQuery { target: Issue { number: 7 }, all_projects: false }))",
    ),
    (
        "links issue #7",
        "Ok(Links(LinksQuery { target: Issue { number: 7 }, all_projects: false }))",
    ),
    (
        "links issue 7 --all-projects",
        "Ok(Links(LinksQuery { target: Issue { number: 7 }, all_projects: true }))",
    ),
    (
        "links branch m118/table",
        "Ok(Links(LinksQuery { target: Branch { name: \"m118/table\" }, all_projects: false }))",
    ),
    (
        "links branch m118/table --all-projects",
        "Ok(Links(LinksQuery { target: Branch { name: \"m118/table\" }, all_projects: true }))",
    ),
    (
        "links session s1",
        "Ok(Links(LinksQuery { target: Session { id: \"s1\" }, all_projects: false }))",
    ),
    (
        "links session s1 --all-projects",
        "Ok(Links(LinksQuery { target: Session { id: \"s1\" }, all_projects: true }))",
    ),
    (
        "session list",
        "Ok(Session(Cli { command: List { since_ms: None, limit: None }, json: false }))",
    ),
    (
        "session list --since 30m",
        "Ok(Session(Cli { command: List { since_ms: Some(1800000), limit: None }, json: false }))",
    ),
    (
        "session list --since 2h",
        "Ok(Session(Cli { command: List { since_ms: Some(7200000), limit: None }, json: false }))",
    ),
    (
        "session list --since 3d",
        "Ok(Session(Cli { command: List { since_ms: Some(259200000), limit: None }, json: false }))",
    ),
    (
        "session list --limit 5",
        "Ok(Session(Cli { command: List { since_ms: None, limit: Some(5) }, json: false }))",
    ),
    (
        "session list --json",
        "Ok(Session(Cli { command: List { since_ms: None, limit: None }, json: true }))",
    ),
    (
        "session list --since 2h --limit 5 --json",
        "Ok(Session(Cli { command: List { since_ms: Some(7200000), limit: Some(5) }, json: true }))",
    ),
    (
        "session list --json --limit 5 --since 1d",
        "Ok(Session(Cli { command: List { since_ms: Some(86400000), limit: Some(5) }, json: true }))",
    ),
    (
        "session show s1",
        "Ok(Session(Cli { command: Record { id: \"s1\" }, json: false }))",
    ),
    (
        "session show s1 --json",
        "Ok(Session(Cli { command: Record { id: \"s1\" }, json: true }))",
    ),
    (
        "session show --json s1",
        "Ok(Session(Cli { command: Record { id: \"s1\" }, json: true }))",
    ),
    (
        "session read s1 --request 3",
        "Ok(Session(Cli { command: Read { id: \"s1\", request: Some(3), from: None, at_unix_ms: None, events: None }, json: false }))",
    ),
    (
        "session read s1 --from 2",
        "Ok(Session(Cli { command: Read { id: \"s1\", request: None, from: Some(2), at_unix_ms: None, events: None }, json: false }))",
    ),
    (
        "session read s1 --from 2 --events 5",
        "Ok(Session(Cli { command: Read { id: \"s1\", request: None, from: Some(2), at_unix_ms: None, events: Some(5) }, json: false }))",
    ),
    (
        "session read s1 --request 3 --events 5 --json",
        "Ok(Session(Cli { command: Read { id: \"s1\", request: Some(3), from: None, at_unix_ms: None, events: Some(5) }, json: true }))",
    ),
    (
        "session read --request 3 s1",
        "Ok(Session(Cli { command: Read { id: \"s1\", request: Some(3), from: None, at_unix_ms: None, events: None }, json: false }))",
    ),
    (
        "session rename s1 \"결제 버그 고치기\"",
        "Ok(Session(Cli { command: Rename { id: \"s1\", name: \"결제 버그 고치기\" }, json: false }))",
    ),
    (
        "session rename s1 --clear",
        "Ok(Session(Cli { command: Rename { id: \"s1\", name: \"\" }, json: false }))",
    ),
    (
        "session rename --clear s1 --json",
        "Ok(Session(Cli { command: Rename { id: \"s1\", name: \"\" }, json: true }))",
    ),
    (
        "session fold-ask a1 --reason \"settled in the PR\"",
        "Ok(FoldAsk { id: \"a1\", reason: \"settled in the PR\" })",
    ),
    (
        "session fold-ask --reason \"settled in the PR\" a1",
        "Ok(FoldAsk { id: \"a1\", reason: \"settled in the PR\" })",
    ),
    (
        "session fold-ask a1 --reason \"settled in the PR\" --json",
        "Ok(FoldAsk { id: \"a1\", reason: \"settled in the PR\" })",
    ),
    (
        "memory show 12",
        "Ok(Memory { command: Show { number: 12, bot: None }, json: false })",
    ),
    (
        "memory show m12",
        "Ok(Memory { command: Show { number: 12, bot: None }, json: false })",
    ),
    (
        "memory forget 3",
        "Ok(Memory { command: Forget { number: 3 }, json: false })",
    ),
    (
        "memory undo 3",
        "Ok(Memory { command: Undo { number: 3 }, json: false })",
    ),
    (
        "memory release 3",
        "Ok(Memory { command: Release { number: 3 }, json: false })",
    ),
    (
        "memory recheck m3",
        "Ok(Memory { command: Recheck { number: 3 }, json: false })",
    ),
    (
        "memory show m12 --json",
        "Ok(Memory { command: Show { number: 12, bot: None }, json: true })",
    ),
    (
        "memory placed 3 docs/a.md --json",
        "Ok(Memory { command: Placed { number: 3, path: \"docs/a.md\" }, json: true })",
    ),
    (
        "memory placed 3 --json",
        "Ok(Memory { command: Placed { number: 3, path: \"--json\" }, json: false })",
    ),
    (
        "memory search --json x",
        "Ok(Memory { command: Search { words: \"--json x\" }, json: false })",
    ),
    (
        "memory search x --json",
        "Ok(Memory { command: Search { words: \"x --json\" }, json: false })",
    ),
    (
        "memory add --json x",
        "Ok(Memory { command: Add { text: \"--json x\" }, json: false })",
    ),
    (
        "memory placed 3 docs/a.md",
        "Ok(Memory { command: Placed { number: 3, path: \"docs/a.md\" }, json: false })",
    ),
    (
        "memory placed 3 --x",
        "Ok(Memory { command: Placed { number: 3, path: \"--x\" }, json: false })",
    ),
    (
        "memory building 3 m118/table docs/a.md",
        "Ok(Memory { command: Building { number: 3, branch: \"m118/table\", path: \"docs/a.md\" }, json: false })",
    ),
    (
        "memory building 3 --branch --path",
        "Ok(Memory { command: Building { number: 3, branch: \"--branch\", path: \"--path\" }, json: false })",
    ),
    (
        "memory unbuilt 3 not needed now",
        "Ok(Memory { command: Unbuilt { number: 3, reason: \"not needed now\" }, json: false })",
    ),
    (
        "memory outdated 3 the api moved",
        "Ok(Memory { command: Outdated { number: 3, reason: \"the api moved\" }, json: false })",
    ),
    (
        "memory skipped 3 one reason",
        "Ok(Memory { command: Skipped { number: 3, reason: \"one reason\" }, json: false })",
    ),
    (
        "memory stale 3 \"what changed\"",
        "Ok(Memory { command: Stale { number: 3, reason: \"what changed\" }, json: false })",
    ),
    (
        "memory stale 3 --reason it moved",
        "Ok(Memory { command: Stale { number: 3, reason: \"--reason it moved\" }, json: false })",
    ),
    (
        "memory search alpha",
        "Ok(Memory { command: Search { words: \"alpha\" }, json: false })",
    ),
    (
        "memory search alpha beta gamma",
        "Ok(Memory { command: Search { words: \"alpha beta gamma\" }, json: false })",
    ),
    (
        "memory search --since yesterday",
        "Ok(Memory { command: Search { words: \"--since yesterday\" }, json: false })",
    ),
    (
        "memory search -- foo",
        "Ok(Memory { command: Search { words: \"-- foo\" }, json: false })",
    ),
    (
        "memory search \"two words\" three",
        "Ok(Memory { command: Search { words: \"two words three\" }, json: false })",
    ),
    (
        "memory add \"a fact about the build\"",
        "Ok(Memory { command: Add { text: \"a fact about the build\" }, json: false })",
    ),
    (
        "memory add a fact in many words",
        "Ok(Memory { command: Add { text: \"a fact in many words\" }, json: false })",
    ),
    (
        "memory add --json is text here",
        "Ok(Memory { command: Add { text: \"--json is text here\" }, json: false })",
    ),
    (
        "memory add -x y",
        "Ok(Memory { command: Add { text: \"-x y\" }, json: false })",
    ),
    (
        "memory add --repo /r --request-id r1",
        "Ok(Memory { command: Add { text: \"--repo /r --request-id r1\" }, json: false })",
    ),
    ("browser help", "Ok(BrowserHelp)"),
    ("browser connect", "Ok(BrowserConnect { display_id: None })"),
    (
        "browser connect --display d1",
        "Ok(BrowserConnect { display_id: Some(\"d1\") })",
    ),
    (
        "browser open https://example.com",
        "Ok(BrowserOpen { target: \"https://example.com\", wait: false, request_id: None, repo: None })",
    ),
    (
        "browser open example.com --wait",
        "Ok(BrowserOpen { target: \"example.com\", wait: true, request_id: None, repo: None })",
    ),
    (
        "browser open index.html --repo /r",
        "Ok(BrowserOpen { target: \"index.html\", wait: false, request_id: None, repo: Some(\"/r\") })",
    ),
    (
        "browser open index.html --request-id r1",
        "Ok(BrowserOpen { target: \"index.html\", wait: false, request_id: Some(\"r1\"), repo: None })",
    ),
    (
        "browser open index.html --wait --repo /r --request-id r1",
        "Ok(BrowserOpen { target: \"index.html\", wait: true, request_id: Some(\"r1\"), repo: Some(\"/r\") })",
    ),
    (
        "browser open --wait index.html",
        "Ok(BrowserOpen { target: \"index.html\", wait: true, request_id: None, repo: None })",
    ),
    (
        "browser open --repo /r --request-id r1 index.html",
        "Ok(BrowserOpen { target: \"index.html\", wait: false, request_id: Some(\"r1\"), repo: Some(\"/r\") })",
    ),
    (
        "browser open localhost:3000 --beside",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    (
        "browser open --beside localhost:3000",
        "Err(\"open no longer takes --beside: run the same command again without --beside; the View opens as a tab of the active View area of your tab's Views\")",
    ),
    (
        "browser snapshot d1",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: false, diff: false, grep: None, json: false }))",
    ),
    (
        "browser snapshot d1 --interactive",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: true, diff: false, grep: None, json: false }))",
    ),
    (
        "browser snapshot d1 --diff",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: false, diff: true, grep: None, json: false }))",
    ),
    (
        "browser snapshot d1 --grep Sign",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: false, diff: false, grep: Some(\"Sign\"), json: false }))",
    ),
    (
        "browser snapshot d1 --interactive --grep \"Sign in\"",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: true, diff: false, grep: Some(\"Sign in\"), json: false }))",
    ),
    (
        "browser snapshot d1 --",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: false, diff: false, grep: None, json: false }))",
    ),
    (
        "browser click d1 @3",
        "Ok(BrowserPage(Click { display: \"d1\", target: Ref { tag: None, number: 3 }, verify: After(300ms) }))",
    ),
    (
        "browser click d1 @f1:3",
        "Ok(BrowserPage(Click { display: \"d1\", target: Ref { tag: Some(\"f1\"), number: 3 }, verify: After(300ms) }))",
    ),
    (
        "browser click d1 --text \"Sign in\"",
        "Ok(BrowserPage(Click { display: \"d1\", target: Text(\"Sign in\"), verify: After(300ms) }))",
    ),
    (
        "browser click d1 --text --verify",
        "Ok(BrowserPage(Click { display: \"d1\", target: Text(\"--verify\"), verify: After(300ms) }))",
    ),
    (
        "browser click d1 --xy 10 20",
        "Ok(BrowserPage(Click { display: \"d1\", target: Point { x: 10.0, y: 20.0, image: false }, verify: After(300ms) }))",
    ),
    (
        "browser click d1 --xy 10.5 -3",
        "Ok(BrowserPage(Click { display: \"d1\", target: Point { x: 10.5, y: -3.0, image: false }, verify: After(300ms) }))",
    ),
    (
        "browser click d1 --xy 1 2 --space image",
        "Ok(BrowserPage(Click { display: \"d1\", target: Point { x: 1.0, y: 2.0, image: true }, verify: After(300ms) }))",
    ),
    (
        "browser click d1 --space css --xy 1 2",
        "Ok(BrowserPage(Click { display: \"d1\", target: Point { x: 1.0, y: 2.0, image: false }, verify: After(300ms) }))",
    ),
    (
        "browser click d1 @3 --verify 500",
        "Ok(BrowserPage(Click { display: \"d1\", target: Ref { tag: None, number: 3 }, verify: After(500ms) }))",
    ),
    (
        "browser click d1 @3 --no-verify",
        "Ok(BrowserPage(Click { display: \"d1\", target: Ref { tag: None, number: 3 }, verify: Off }))",
    ),
    (
        "browser click d1 --verify 0 --text Go",
        "Ok(BrowserPage(Click { display: \"d1\", target: Text(\"Go\"), verify: After(0ns) }))",
    ),
    (
        "browser click d1 -- @3",
        "Ok(BrowserPage(Click { display: \"d1\", target: Ref { tag: None, number: 3 }, verify: After(300ms) }))",
    ),
    (
        "browser fill d1 @2 hello",
        "Ok(BrowserPage(Fill { display: \"d1\", target: Ref { tag: None, number: 2 }, text: \"hello\", verify: After(300ms) }))",
    ),
    (
        "browser fill d1 @2 \"two words\"",
        "Ok(BrowserPage(Fill { display: \"d1\", target: Ref { tag: None, number: 2 }, text: \"two words\", verify: After(300ms) }))",
    ),
    (
        "browser fill d1 @2 -- --text",
        "Ok(BrowserPage(Fill { display: \"d1\", target: Ref { tag: None, number: 2 }, text: \"--text\", verify: After(300ms) }))",
    ),
    (
        "browser fill d1 @2 hello --no-verify",
        "Ok(BrowserPage(Fill { display: \"d1\", target: Ref { tag: None, number: 2 }, text: \"hello\", verify: Off }))",
    ),
    (
        "browser fill d1 -- @2 --x",
        "Ok(BrowserPage(Fill { display: \"d1\", target: Ref { tag: None, number: 2 }, text: \"--x\", verify: After(300ms) }))",
    ),
    (
        "browser type d1 hello",
        "Ok(BrowserPage(Type { display: \"d1\", text: \"hello\", verify: After(300ms) }))",
    ),
    (
        "browser type d1 \"two words\"",
        "Ok(BrowserPage(Type { display: \"d1\", text: \"two words\", verify: After(300ms) }))",
    ),
    (
        "browser type d1 -x",
        "Ok(BrowserPage(Type { display: \"d1\", text: \"-x\", verify: After(300ms) }))",
    ),
    (
        "browser type d1 -- --flag",
        "Ok(BrowserPage(Type { display: \"d1\", text: \"--flag\", verify: After(300ms) }))",
    ),
    (
        "browser type d1 hello --verify 20000",
        "Ok(BrowserPage(Type { display: \"d1\", text: \"hello\", verify: After(10s) }))",
    ),
    (
        "browser press d1 Enter",
        "Ok(BrowserPage(Press { display: \"d1\", key: \"Enter\", verify: After(300ms) }))",
    ),
    (
        "browser press d1 Enter --no-verify",
        "Ok(BrowserPage(Press { display: \"d1\", key: \"Enter\", verify: Off }))",
    ),
    (
        "browser hover d1 @2",
        "Ok(BrowserPage(Hover { display: \"d1\", target: Ref { tag: None, number: 2 }, verify: After(300ms) }))",
    ),
    (
        "browser hover d1 --xy 1 2",
        "Ok(BrowserPage(Hover { display: \"d1\", target: Point { x: 1.0, y: 2.0, image: false }, verify: After(300ms) }))",
    ),
    (
        "browser hover d1 --xy 1 2 --space css",
        "Ok(BrowserPage(Hover { display: \"d1\", target: Point { x: 1.0, y: 2.0, image: false }, verify: After(300ms) }))",
    ),
    (
        "browser hover d1 @2 --verify 100",
        "Ok(BrowserPage(Hover { display: \"d1\", target: Ref { tag: None, number: 2 }, verify: After(100ms) }))",
    ),
    (
        "browser drag d1 @1 @2",
        "Ok(BrowserPage(Drag { display: \"d1\", from: Ref { tag: None, number: 1 }, to: Ref { tag: None, number: 2 }, mode: Auto, verify: After(300ms) }))",
    ),
    (
        "browser drag d1 10,20 30,40",
        "Ok(BrowserPage(Drag { display: \"d1\", from: Point { x: 10.0, y: 20.0, image: false }, to: Point { x: 30.0, y: 40.0, image: false }, mode: Auto, verify: After(300ms) }))",
    ),
    (
        "browser drag d1 -5,3 @2",
        "Ok(BrowserPage(Drag { display: \"d1\", from: Point { x: -5.0, y: 3.0, image: false }, to: Ref { tag: None, number: 2 }, mode: Auto, verify: After(300ms) }))",
    ),
    (
        "browser drag d1 @1 30,40 --mode html5 --space image",
        "Ok(BrowserPage(Drag { display: \"d1\", from: Ref { tag: None, number: 1 }, to: Point { x: 30.0, y: 40.0, image: true }, mode: Html5, verify: After(300ms) }))",
    ),
    (
        "browser drag d1 @1 @2 --mode pointer --no-verify",
        "Ok(BrowserPage(Drag { display: \"d1\", from: Ref { tag: None, number: 1 }, to: Ref { tag: None, number: 2 }, mode: Pointer, verify: Off }))",
    ),
    (
        "browser drag d1 --mode auto @1 @2",
        "Ok(BrowserPage(Drag { display: \"d1\", from: Ref { tag: None, number: 1 }, to: Ref { tag: None, number: 2 }, mode: Auto, verify: After(300ms) }))",
    ),
    (
        "browser scroll d1 up",
        "Ok(BrowserPage(Scroll { display: \"d1\", direction: Some(true), target: None, verify: After(300ms) }))",
    ),
    (
        "browser scroll d1 down",
        "Ok(BrowserPage(Scroll { display: \"d1\", direction: Some(false), target: None, verify: After(300ms) }))",
    ),
    (
        "browser scroll d1 @4",
        "Ok(BrowserPage(Scroll { display: \"d1\", direction: None, target: Some(Ref { tag: None, number: 4 }), verify: After(300ms) }))",
    ),
    (
        "browser scroll d1 down --verify 100",
        "Ok(BrowserPage(Scroll { display: \"d1\", direction: Some(false), target: None, verify: After(100ms) }))",
    ),
    (
        "browser wait d1 --text Done",
        "Ok(BrowserPage(Wait { display: \"d1\", wait: Text(\"Done\"), timeout: 5s }))",
    ),
    (
        "browser wait d1 --selector .x",
        "Ok(BrowserPage(Wait { display: \"d1\", wait: Selector { selector: \".x\", gone: false }, timeout: 5s }))",
    ),
    (
        "browser wait d1 --selector @3 --gone",
        "Ok(BrowserPage(Wait { display: \"d1\", wait: Selector { selector: \"@3\", gone: true }, timeout: 5s }))",
    ),
    (
        "browser wait d1 --text Done --timeout 2000",
        "Ok(BrowserPage(Wait { display: \"d1\", wait: Text(\"Done\"), timeout: 2s }))",
    ),
    (
        "browser wait d1 --timeout 90000 --selector .x",
        "Ok(BrowserPage(Wait { display: \"d1\", wait: Selector { selector: \".x\", gone: false }, timeout: 60s }))",
    ),
    (
        "browser screenshot d1 /tmp/a.png",
        "Ok(BrowserPage(Screenshot { display: \"d1\", path: \"/tmp/a.png\", target: None }))",
    ),
    (
        "browser screenshot d1 /tmp/a.png --ref @2",
        "Ok(BrowserPage(Screenshot { display: \"d1\", path: \"/tmp/a.png\", target: Some(Ref { tag: None, number: 2 }) }))",
    ),
    (
        "browser screenshot d1 --ref @f1:2 out.png",
        "Ok(BrowserPage(Screenshot { display: \"d1\", path: \"out.png\", target: Some(Ref { tag: Some(\"f1\"), number: 2 }) }))",
    ),
    (
        "browser eval d1 document.title",
        "Ok(BrowserPage(Eval { display: \"d1\", expression: \"document.title\" }))",
    ),
    (
        "browser eval d1 \"1 + 1\"",
        "Ok(BrowserPage(Eval { display: \"d1\", expression: \"1 + 1\" }))",
    ),
    (
        "browser eval d1 -- --x",
        "Ok(BrowserPage(Eval { display: \"d1\", expression: \"--x\" }))",
    ),
    (
        "browser console d1",
        "Ok(BrowserPage(Console { display: \"d1\", json: false }))",
    ),
    (
        "browser network d1",
        "Ok(BrowserPage(Network { display: \"d1\", json: false }))",
    ),
    (
        "browser snapshot d1 --verify 300",
        "Ok(BrowserPage(Snapshot { display: \"d1\", interactive: false, diff: false, grep: None, json: false }))",
    ),
    (
        "browser wait d1 --text Done --verify 300",
        "Ok(BrowserPage(Wait { display: \"d1\", wait: Text(\"Done\"), timeout: 5s }))",
    ),
    (
        "browser screenshot d1 /tmp/a.png --verify 300",
        "Ok(BrowserPage(Screenshot { display: \"d1\", path: \"/tmp/a.png\", target: None }))",
    ),
    (
        "browser eval d1 1 --verify 300",
        "Ok(BrowserPage(Eval { display: \"d1\", expression: \"1\" }))",
    ),
    (
        "browser console d1 --verify 0300",
        "Ok(BrowserPage(Console { display: \"d1\", json: false }))",
    ),
    (
        "browser network d1 --verify 300",
        "Ok(BrowserPage(Network { display: \"d1\", json: false }))",
    ),
];

#[test]
fn each_form_of_the_seven_topics_parses_as_it_did() {
    let mut wrong = Vec::new();
    for (line, parsed) in FORMS {
        let now = format!("{:?}", parse_args(&words(line)));
        if now != *parsed {
            wrong.push(format!("hide {line}\n  was: {parsed}\n  now: {now}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(FORMS.len() > 150, "only {} forms", FORMS.len());
}
