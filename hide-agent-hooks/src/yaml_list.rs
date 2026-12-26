//! One name in one list of an operator's YAML settings, put in and taken out
//! as lines of text, so their comments, order and every other byte stay.
//!
//! It reads the two shapes such a list is written in, `list:` with one
//! `- name` per line and `list: [a, b]` on one line, inside a top-level
//! section written as a block. Anything else (an anchor, a list over several
//! lines, a section twice, a tab) is refused with what to do by hand, never
//! guessed at. What an addition had to make, the list's line or the section's,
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
            insert(&mut lines, after + 1, format!("{:indent$}- {name}", ""));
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
    let made = lines.concat();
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
        Some(List::Block { items, .. }) => {
            for (line, _) in items.iter().rev().filter(|(_, item)| item == name) {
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
    Ok(lines.concat())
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
            line.starts_with('{') || line.starts_with(&format!("\"{}\"", at.section))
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
            let mut items = Vec::new();
            for line in &body[at_body + 1..] {
                let text = &lines[*line];
                // Items stand as far in as their key or further.
                let Some(item) = text.trim_start().strip_prefix("- ") else {
                    if indent(text) <= section.indent {
                        break;
                    }
                    // More of an item that is no plain name.
                    continue;
                };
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
                "plugins:\n  enabled:\n    - hide\nmodel: x\n".to_owned(),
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

    /// The operator and the agent change the list too, and only `hide` goes.
    #[test]
    fn a_removal_takes_the_name_alone_wherever_it_now_stands() {
        let text = "plugins:\n  enabled:\n    - a\n    - \"hide\" # theirs\n    - hide-other\n    - name: b\n      at: hide\n";
        assert_eq!(
            remove(text, ON, "hide").unwrap(),
            "plugins:\n  enabled:\n    - a\n    - hide-other\n    - name: b\n      at: hide\n"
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
        ] {
            assert!(add(text, ON, "hide").is_err(), "{text}");
            assert!(remove(text, ON, "hide").is_err(), "{text}");
        }
    }
}
