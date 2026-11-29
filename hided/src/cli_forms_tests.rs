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
const FORMS: &[(&str, &str)] = &[];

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

/// The forms, one per line; printed as `FORMS` entries by
/// `print_forms` while the list is first written.
const LINES: &str = r#"
file open a.md
file open "./보고서 1.md"
file open a.md --repo /r
file open a.md --request-id r1
file open a.md --repo /r --request-id r1
file open a.md --request-id r1 --repo /r
file open a.md --beside
file open a.md --repo /r --beside
file open a.md --request-id r1 --beside
diff open a.md
diff open a.md --repo /r
diff open a.md --request-id r1
diff open a.md --repo /r --request-id r1
diff open a.md --request-id r1 --repo /r
diff open a.md --beside
diff open a.md --repo /r --beside
view list
view list --session here
view list --session s1
view show v1
view select v1
view select v1 --request-id r1
view close v1
view close v1 --request-id r1
view split v1 --area a1 --edge left
view split v1 --area a1 --edge right
view split v1 --area a1 --edge up
view split v1 --area a1 --edge down --request-id r1
view split v1 --edge left --area a1
view split v1 --request-id r1 --edge down --area a1
view move v1 --area a1 --index 2
view move v1 --index 0 --area a1
view move v1 --area a1 --index 2 --request-id r1
links pr 12
links pr #12
links pr !12
links pr https://github.com/o/r/pull/12
links pr 12 --all-projects
links pr --all-projects 12
links --all-projects pr 12
links issue 7
links issue #7
links issue 7 --all-projects
links branch m118/table
links branch m118/table --all-projects
links session s1
links session s1 --all-projects
session list
session list --since 30m
session list --since 2h
session list --since 3d
session list --limit 5
session list --json
session list --since 2h --limit 5 --json
session list --json --limit 5 --since 1d
session show s1
session show s1 --json
session show --json s1
session read s1 --request 3
session read s1 --from 2
session read s1 --from 2 --events 5
session read s1 --request 3 --events 5 --json
session read --request 3 s1
session fold-ask a1 --reason "settled in the PR"
session fold-ask --reason "settled in the PR" a1
session fold-ask a1 --reason "settled in the PR" --json
memory show 12
memory show m12
memory forget 3
memory undo 3
memory release 3
memory recheck m3
memory placed 3 docs/a.md
memory placed 3 --x
memory building 3 m118/table docs/a.md
memory building 3 --branch --path
memory unbuilt 3 not needed now
memory outdated 3 the api moved
memory skipped 3 one reason
memory stale 3 "what changed"
memory stale 3 --reason it moved
memory search alpha
memory search alpha beta gamma
memory search --since yesterday
memory search -- foo
memory search "two words" three
memory add "a fact about the build"
memory add a fact in many words
memory add --json is text here
memory add -x y
memory add --repo /r --request-id r1
browser help
browser connect
browser connect --display d1
browser open https://example.com
browser open example.com --wait
browser open index.html --repo /r
browser open index.html --request-id r1
browser open index.html --wait --repo /r --request-id r1
browser open --wait index.html
browser open --repo /r --request-id r1 index.html
browser open localhost:3000 --beside
browser open --beside localhost:3000
browser snapshot d1
browser snapshot d1 --interactive
browser snapshot d1 --diff
browser snapshot d1 --grep Sign
browser snapshot d1 --interactive --grep "Sign in"
browser snapshot d1 --
browser click d1 @3
browser click d1 @f1:3
browser click d1 --text "Sign in"
browser click d1 --text --verify
browser click d1 --xy 10 20
browser click d1 --xy 10.5 -3
browser click d1 --xy 1 2 --space image
browser click d1 --space css --xy 1 2
browser click d1 @3 --verify 500
browser click d1 @3 --no-verify
browser click d1 --verify 0 --text Go
browser click d1 -- @3
browser fill d1 @2 hello
browser fill d1 @2 "two words"
browser fill d1 @2 -- --text
browser fill d1 @2 hello --no-verify
browser fill d1 -- @2 --x
browser type d1 hello
browser type d1 "two words"
browser type d1 -x
browser type d1 -- --flag
browser type d1 hello --verify 20000
browser press d1 Enter
browser press d1 Enter --no-verify
browser hover d1 @2
browser hover d1 --xy 1 2
browser hover d1 --xy 1 2 --space css
browser hover d1 @2 --verify 100
browser drag d1 @1 @2
browser drag d1 10,20 30,40
browser drag d1 -5,3 @2
browser drag d1 @1 30,40 --mode html5 --space image
browser drag d1 @1 @2 --mode pointer --no-verify
browser drag d1 --mode auto @1 @2
browser scroll d1 up
browser scroll d1 down
browser scroll d1 @4
browser scroll d1 down --verify 100
browser wait d1 --text Done
browser wait d1 --selector .x
browser wait d1 --selector @3 --gone
browser wait d1 --text Done --timeout 2000
browser wait d1 --timeout 90000 --selector .x
browser screenshot d1 /tmp/a.png
browser screenshot d1 /tmp/a.png --ref @2
browser screenshot d1 --ref @f1:2 out.png
browser eval d1 document.title
browser eval d1 "1 + 1"
browser eval d1 -- --x
browser console d1
browser network d1
"#;

#[test]
#[ignore = "prints the FORMS entries while the list is first written"]
fn print_forms() {
    for line in LINES.lines().filter(|line| !line.is_empty()) {
        let parsed = format!("{:?}", parse_args(&words(line)));
        println!("PIN    ({line:?}, {parsed:?}),");
    }
}
