//! The files a path of a gjc tool call names, by the grammar gjc 0.24.1 opens
//! it with (`packages/coding-agent/src/tools/path-utils.ts`): a leading `@`
//! before an absolute or home path, a `file:` address, and after a read's
//! path the lines wanted of it.

/// The file gjc opens for `given`. What it takes off is never part of a file's
/// name to it, so a file that bears such a name itself is one it cannot open.
pub(super) fn named(tool: &str, given: &str) -> String {
    // Its `read` alone takes a selector.
    opened(match tool {
        "read" => without_selector(given),
        _ => given,
    })
}

fn opened(path: &str) -> String {
    let path = path
        .strip_prefix('@')
        .filter(|rest| {
            rest.starts_with(['/', '\\'])
                || *rest == "~"
                || rest.starts_with("~/")
                || drive(rest).is_some_and(|after| after.starts_with(['/', '\\']))
        })
        .unwrap_or(path);
    hide_platform::path::from_file_url(path).map_or_else(|| path.to_owned(), |(path, _)| path)
}

/// What follows a Windows drive's colon.
fn drive(path: &str) -> Option<&str> {
    let after = path.get(1..)?.strip_prefix(':')?;
    path.starts_with(|first: char| first.is_ascii_alphabetic())
        .then_some(after)
}

/// `path` without the selector gjc's `read` takes after it: a list of line
/// ranges, `raw` or `conflicts`, or one list and `raw` in either order.
fn without_selector(path: &str) -> &str {
    let Some((base, last)) = split(path) else {
        return path;
    };
    if !(lines(last) || raw(last) || last.eq_ignore_ascii_case("conflicts")) {
        return path;
    }
    match split(base) {
        Some((outer, inner)) if (raw(inner) && lines(last)) || (lines(inner) && raw(last)) => outer,
        _ => base,
    }
}

/// The two sides of the last colon, none where nothing stands before it.
fn split(path: &str) -> Option<(&str, &str)> {
    path.rsplit_once(':').filter(|(base, _)| !base.is_empty())
}

fn raw(text: &str) -> bool {
    text.eq_ignore_ascii_case("raw")
}

/// `50`, `L50`, `50-`, `50-80`, `50+10`, and several of them by commas.
fn lines(text: &str) -> bool {
    let number = |text: &str| {
        let digits = text.strip_prefix(['L', 'l']).unwrap_or(text);
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    };
    text.split(',')
        .all(|range| match range.split_once(['-', '+']) {
            None => number(range),
            Some((from, "")) => number(from) && range.ends_with('-'),
            Some((from, to)) => number(from) && number(to),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reads_selector_is_no_part_of_the_file_it_names() {
        for selector in [
            "1",
            "L5",
            "1-50",
            "50-",
            "50+10",
            "1-5,L9-12",
            "raw",
            "RAW",
            "conflicts",
            "1-50:raw",
            "raw:1-50",
        ] {
            let given = format!("sub/.env:{selector}");
            assert_eq!(named("read", &given), "sub/.env", "{selector}");
        }
    }

    #[test]
    fn a_colon_that_starts_no_selector_stays_in_the_path() {
        for path in [
            ".env",
            "a:b",
            ".env:",
            ".env:x",
            ".env:-5",
            ".env:5+",
            ":1-5",
            r"C:\r\.env",
        ] {
            assert_eq!(named("read", path), path);
        }
        // Two ranges are no compound selector: the last alone comes off.
        assert_eq!(named("read", "a:1:2"), "a:1");
        assert_eq!(named("read", r"C:\r\.env:1-5"), r"C:\r\.env");
        // A write takes no selector: this is the file's whole name.
        assert_eq!(named("write", ".env:1-5"), ".env:1-5");
    }

    #[test]
    fn a_shorthand_or_an_address_names_the_file_behind_it() {
        for (given, opened) in [
            ("@/r/.env", "/r/.env"),
            ("@~/.env", "~/.env"),
            (r"@C:\r\.env", r"C:\r\.env"),
        ] {
            assert_eq!(named("edit", given), opened);
        }
        assert_eq!(named("edit", "@notes.md"), "@notes.md");
        assert_eq!(named("read", "file:///r/%2Eenv:1-5"), "/r/.env");
        assert_eq!(named("read", "file:///C:/r/%2Eenv:1-5"), "C:/r/.env");
    }
}
