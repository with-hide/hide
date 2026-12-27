//! One name in one list of an operator's YAML settings, put in and taken out
//! as lines of text, so their comments, order and every other byte stay.
//!
//! It reads the two shapes such a list is written in, `list:` with one
//! `- name` per line and `list: [a, b]` on one line, inside a top-level
//! section written as a block. Anything else (an anchor, a list over several
//! lines, an item over several, a key in quotes, a section twice, a tab) is
//! refused with what to do by hand, never guessed at. What an addition had to make, the list's line or the section's,
//! says so in a comment, so the removal takes out exactly those lines.

/// The comment of a line this module made where the settings had none.
const MADE: &str = "# added by Hide";

/// Where the names stand: `section:` at the top level, its `list:` below.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ListAt {
    pub section: &'static str,
    pub list: &'static str,
}

/// Whether `name` stands in the list; a settings file without the list, or
/// without the section, lists nothing.
pub fn holds(text: &str, at: ListAt, name: &str) -> Result<bool, String> {
    Ok(match find(text, at)?.list {
        Some(List::Block { items, .. }) => items.iter().any(|(_, item)| item == name),
        Some(List::Inline { items, .. }) => items.iter().any(|item| item == name),
        None => false,
    })
}

/// `text` with `name` in the list, the last of it.
pub fn add(text: &str, at: ListAt, name: &str) -> Result<String, String> {
    if holds(text, at, name)? {
        return Ok(text.to_owned());
    }
    let found = find(text, at)?;
    let mut lines = found.lines;
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let insert = |lines: &mut Vec<String>, at: usize, made: String| {
        // A last line without its newline gets one, or the two would join.
        if let Some(before) = at.checked_sub(1).and_then(|at| lines.get_mut(at))
            && !before.ends_with('\n')
        {
            before.push_str(end);
        }
        lines.insert(at, format!("{made}{end}"));
    };
    match (found.list, found.section) {
        (Some(List::Inline { line, mut items }), _) => {
            items.push(name.to_owned());
            lines[line] = inline(&lines[line], &items);
        }
        (Some(List::Block { line, items }), section) => {
            let (after, indent) = match items.last() {
                Some((last, _)) => (*last, indent(&lines[*last])),
                None => (line, section.map_or(4, |section| section.indent + 2)),
            };
            // Alone under a key that said nothing, which the removal gives back.
            let made = if items.is_empty() {
                format!("  {MADE}")
            } else {
                String::new()
            };
            insert(
                &mut lines,
                after + 1,
                format!("{:indent$}- {name}{made}", ""),
            );
        }
        (None, Some(section)) => {
            let made = format!(
                "{:indent$}{}: [{name}]  {MADE}",
                "",
                at.list,
                indent = section.indent
            );
            insert(&mut lines, section.last + 1, made);
        }
        (None, None) => {
            let end = lines.len();
            insert(&mut lines, end, format!("{}:  {MADE}", at.section));
            insert(
                &mut lines,
                end + 1,
                format!("  {}: [{name}]  {MADE}", at.list),
            );
        }
    }
    let made = as_it_ended(text, lines.concat());
    // What was written is read back: an edit that did not say what it meant
    // to is never kept.
    match holds(&made, at, name) {
        Ok(true) => Ok(made),
        _ => Err(by_hand(at)),
    }
}

/// `text` with every `name` out of the list, and the lines [`add`] made for
/// it alone.
pub fn remove(text: &str, at: ListAt, name: &str) -> Result<String, String> {
    let found = find(text, at)?;
    let mut lines = found.lines;
    match found.list {
        Some(List::Block { line, items }) => {
            let (own, left): (Vec<_>, Vec<_>) = items.iter().partition(|(_, item)| item == name);
            let blank = own
                .iter()
                .any(|(line, _)| lines[*line].trim_end().ends_with(MADE));
            if !own.is_empty() && left.is_empty() && !blank {
                // A key with nothing under it reads as never set, which is
                // not the empty list this leaves.
                lines[line] = emptied(&lines[line], at.list);
            }
            for (line, _) in own.iter().rev() {
                lines.remove(*line);
            }
        }
        Some(List::Inline { line, items }) if items.iter().any(|item| item == name) => {
            let left: Vec<String> = items.into_iter().filter(|item| item != name).collect();
            if left.is_empty() && lines[line].trim_end().ends_with(MADE) {
                lines.remove(line);
                let section = found.section.map(|section| section.line);
                if let Some(section) = section
                    && lines[section].trim_end().ends_with(MADE)
                    && find(&lines.concat(), at)?.bare
                {
                    lines.remove(section);
                }
            } else {
                lines[line] = inline(&lines[line], &left);
            }
        }
        Some(List::Inline { .. }) | None => {}
    }
    Ok(as_it_ended(text, lines.concat()))
}

/// `made` with no newline at its end where `text` had none.
fn as_it_ended(text: &str, mut made: String) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        let kept = made.trim_end_matches(['\r', '\n']).len();
        made.truncate(kept);
    }
    made
}

struct Found {
    lines: Vec<String>,
    section: Option<Section>,
    list: Option<List>,
    /// The section is there with nothing in it.
    bare: bool,
}

#[derive(Clone, Copy)]
struct Section {
    line: usize,
    /// How far its keys stand in.
    indent: usize,
    /// Its last line that is a key or a value of it.
    last: usize,
}

enum List {
    /// `list:` and an item a line, each by its line.
    Block {
        line: usize,
        items: Vec<(usize, String)>,
    },
    /// `list: [a, b]`.
    Inline { line: usize, items: Vec<String> },
}

fn by_hand(at: ListAt) -> String {
    format!(
        "its `{}` section is written in a way Hide does not edit",
        at.section
    )
}

fn find(text: &str, at: ListAt) -> Result<Found, String> {
    let refused = || by_hand(at);
    let lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let mut heads = lines
        .iter()
        .enumerate()
        .filter_map(|(line, text)| Some((line, value(text, 0, at.section)?)));
    let Some((head, said)) = heads.next() else {
        // A document in braces, or a key in quotes, may still name it.
        let elsewhere = lines.iter().any(|line| {
            let line = line.trim_start();
            line.starts_with('{') || quoted_key(line, at.section)
        });
        return if elsewhere {
            Err(refused())
        } else {
            Ok(Found {
                lines,
                section: None,
                list: None,
                bare: false,
            })
        };
    };
    // YAML takes no tab in an indentation, and a line's depth is read in spaces.
    let tabbed = |line: &String| !blank(line) && line.trim_start_matches(' ').starts_with('\t');
    if heads.next().is_some() || !said.is_empty() || lines[head + 1..].iter().any(tabbed) {
        return Err(refused());
    }
    // The section runs to the next key at the top level; a comment there is
    // no key.
    let body: Vec<usize> = (head + 1..lines.len())
        .take_while(|line| blank(&lines[*line]) || indent(&lines[*line]) > 0)
        .filter(|line| !blank(&lines[*line]))
        .collect();
    let section = Section {
        line: head,
        indent: body.first().map_or(2, |line| indent(&lines[*line])),
        last: body.last().copied().unwrap_or(head),
    };
    if body
        .iter()
        .any(|line| quoted_key(lines[*line].trim_start(), at.list))
    {
        return Err(refused());
    }
    let mut keys = body.iter().enumerate().filter_map(|(at_body, line)| {
        Some((
            at_body,
            *line,
            value(&lines[*line], section.indent, at.list)?,
        ))
    });
    let list = match (keys.next(), keys.next()) {
        (None, _) => None,
        (Some(_), Some(_)) => return Err(refused()),
        (Some((at_body, line, said)), None) if said.is_empty() => {
            let mut items: Vec<(usize, String)> = Vec::new();
            for line in &body[at_body + 1..] {
                let text = &lines[*line];
                // Items stand as far in as their key or further, each as far
                // as the first.
                let first = items.first().map(|(first, _)| indent(&lines[*first]));
                let item = text.trim_start().strip_prefix("- ");
                if item.is_none() && indent(text) <= section.indent {
                    break;
                }
                let item = item
                    .filter(|_| first.is_none_or(|first| first == indent(text)))
                    // An item over several lines, or one that holds a list.
                    .ok_or_else(refused)?;
                items.push((*line, scalar(item)));
            }
            Some(List::Block { line, items })
        }
        (Some((_, line, said)), None) => {
            let inner = said
                .strip_prefix('[')
                .and_then(|said| said.strip_suffix(']'))
                .filter(|inner| !inner.contains(['[', '{', '"', '\'', '&', '*', '#']))
                .ok_or_else(refused)?;
            let items = inner
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect();
            Some(List::Inline { line, items })
        }
    };
    Ok(Found {
        bare: body.is_empty(),
        lines,
        section: Some(section),
        list,
    })
}

/// Whether `line` starts with `key` in quotes, which YAML takes for the same
/// key.
fn quoted_key(line: &str, key: &str) -> bool {
    ['"', '\''].iter().any(|quote| {
        line.strip_prefix(*quote)
            .and_then(|line| line.strip_prefix(key))
            .is_some_and(|line| line.starts_with(*quote))
    })
}

/// The line of `key:` that begins a list, with the empty list on it and its
/// comment kept.
fn emptied(line: &str, key: &str) -> String {
    let end = line.len() - line.trim_start().len() + key.len() + 1;
    format!("{} []{}", &line[..end], &line[end..])
}

/// What stands after `key:` on `line` at `depth`, without its comment;
/// `None` when the line is another.
fn value(line: &str, depth: usize, key: &str) -> Option<String> {
    if indent(line) != depth || line.trim_start().len() + depth != line.len() {
        return None;
    }
    let rest = line.trim().strip_prefix(key)?.strip_prefix(':')?;
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    Some(uncommented(rest).to_owned())
}

/// `text` up to its comment, which starts at a `#` after a space.
fn uncommented(text: &str) -> &str {
    let end = text
        .match_indices('#')
        .find(|(at, _)| *at == 0 || text[..*at].ends_with([' ', '\t']))
        .map_or(text.len(), |(at, _)| at);
    text[..end].trim()
}

/// An item's name, plain or in quotes.
fn scalar(item: &str) -> String {
    let item = uncommented(item);
    for quote in ['"', '\''] {
        if let Some(inner) = item
            .strip_prefix(quote)
            .and_then(|item| item.strip_suffix(quote))
        {
            return inner.to_owned();
        }
    }
    item.to_owned()
}

fn blank(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with('#')
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// `line` with its bracketed names replaced by `items`, all else kept.
fn inline(line: &str, items: &[String]) -> String {
    let (open, close) = (line.find('['), line.find(']'));
    let (Some(open), Some(close)) = (open, close) else {
        return line.to_owned();
    };
    format!("{}{}{}", &line[..=open], items.join(", "), &line[close..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: ListAt = ListAt {
        section: "plugins",
        list: "enabled",
    };

    /// Every shape the list is written in: `hide` goes in once, the rest is
    /// untouched, and taking it out gives back the very bytes.
    #[test]
    fn a_name_goes_in_and_comes_out_with_every_other_byte_kept() {
        let block = "# Mine\nplugins:\n  # deadline\n  clone_timeout_seconds: 300\n\n# =====\n# Model\n# =====\n  enabled:\n    - google  # keep\n    - 'web/x'\n  disabled: []\nmodel:\n  default: \"a\" # b\n";
        for (before, after) in [
            (
                block.to_owned(),
                block.replace("    - 'web/x'\n", "    - 'web/x'\n    - hide\n"),
            ),
            (
                "plugins:\r\n  enabled:\r\n  - a\r\nmodel: x\r\n".to_owned(),
                "plugins:\r\n  enabled:\r\n  - a\r\n  - hide\r\nmodel: x\r\n".to_owned(),
            ),
            (
                "plugins:\n  enabled: []  # none yet\n".to_owned(),
                "plugins:\n  enabled: [hide]  # none yet\n".to_owned(),
            ),
            (
                "plugins:\n    enabled: [a, b]\n".to_owned(),
                "plugins:\n    enabled: [a, b, hide]\n".to_owned(),
            ),
            (
                "plugins:\n  enabled:\nmodel: x\n".to_owned(),
                "plugins:\n  enabled:\n    - hide  # added by Hide\nmodel: x\n".to_owned(),
            ),
            (
                "plugins:\n  isolation: host\n\n# next\nmodel: x\n".to_owned(),
                "plugins:\n  isolation: host\n  enabled: [hide]  # added by Hide\n\n# next\nmodel: x\n"
                    .to_owned(),
            ),
            (
                "model: x\n".to_owned(),
                "model: x\nplugins:  # added by Hide\n  enabled: [hide]  # added by Hide\n".to_owned(),
            ),
            (
                String::new(),
                "plugins:  # added by Hide\n  enabled: [hide]  # added by Hide\n".to_owned(),
            ),
        ] {
            assert!(!holds(&before, ON, "hide").unwrap(), "{before}");
            let added = add(&before, ON, "hide").unwrap();
            assert_eq!(added, after);
            assert_eq!(add(&added, ON, "hide").unwrap(), after);
            assert_eq!(remove(&added, ON, "hide").unwrap(), before);
            assert_eq!(remove(&before, ON, "hide").unwrap(), before);
        }
    }

    /// A file whose last line has no newline has none after either.
    #[test]
    fn a_file_with_no_newline_at_its_end_gets_none() {
        for (before, after) in [
            (
                "plugins:\n  enabled:\n    - a",
                "plugins:\n  enabled:\n    - a\n    - hide",
            ),
            (
                "model: x",
                "model: x\nplugins:  # added by Hide\n  enabled: [hide]  # added by Hide",
            ),
        ] {
            let added = add(before, ON, "hide").unwrap();
            assert_eq!(added, after);
            assert_eq!(remove(&added, ON, "hide").unwrap(), before);
        }
    }

    /// The operator and the agent change the list too, and only `hide` goes.
    #[test]
    fn a_removal_takes_the_name_alone_wherever_it_now_stands() {
        let text = "plugins:\n  enabled:\n    - a\n    - \"hide\" # theirs\n    - hide-other\n";
        assert_eq!(
            remove(text, ON, "hide").unwrap(),
            "plugins:\n  enabled:\n    - a\n    - hide-other\n"
        );
        // The last of a list the operator wrote leaves the empty list, not a
        // key with no value, which reads as never set.
        assert_eq!(
            remove(
                "plugins:\n  enabled:  # mine\n    - hide\n  x: 1\n",
                ON,
                "hide"
            )
            .unwrap(),
            "plugins:\n  enabled: []  # mine\n  x: 1\n"
        );
        // A name was added to the line Hide made: the line is theirs now.
        assert_eq!(
            remove(
                "plugins:\n  enabled: [hide, a]  # added by Hide\n",
                ON,
                "hide"
            )
            .unwrap(),
            "plugins:\n  enabled: [a]  # added by Hide\n"
        );
    }

    #[test]
    fn a_shape_that_cannot_be_edited_by_line_is_refused() {
        for text in [
            "plugins: {enabled: [a]}\n",
            "plugins: *shared\n",
            "{plugins: {enabled: []}}\n",
            "\"plugins\":\n  enabled: []\n",
            "plugins:\n  enabled: []\nplugins:\n  enabled: []\n",
            "plugins:\n  enabled: []\n  enabled: [a]\n",
            "plugins:\n  enabled: [\n    a]\n",
            "plugins:\n  enabled: ['a, b']\n",
            "plugins:\n  enabled: null\n",
            "plugins:\n\tenabled: []\n",
            "'plugins':\n  enabled: []\n",
            "plugins:\n  'enabled': []\n",
            "plugins:\n  enabled:\n    - name: b\n      at: hide\n",
            "plugins:\n  enabled:\n    - a\n    - >\n      hide\n",
            "plugins:\n  enabled:\n    - a\n      - hide\n",
        ] {
            assert!(add(text, ON, "hide").is_err(), "{text}");
            assert!(remove(text, ON, "hide").is_err(), "{text}");
        }
    }
}
