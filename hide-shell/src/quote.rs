// Partly derived from Herdr v0.9.5 (https://github.com/herdrdev/herdr,
// commit 2ecf19a), the shell quoting in src/platform/{macos,linux,mod}.rs
// and `quote_windows_command_line_arg` of src/platform/windows.rs, extracted
// from hide-core/src/engine/own/shell_line.rs.
// Copyright 2025 herdr contributors. Licensed under the Apache License,
// Version 2.0; see NOTICE at the repository root.
// Changed by Hide: shared single-quote escaping, with PowerShell's four
// typographic quote characters handled alongside the ASCII apostrophe.

//! How a word is written so that a shell reads it back unchanged: the one
//! single-quoting rule each shell family gets, shared by the hooks' installed
//! commands (`hide-agent-hooks`), the core's own engine's start and resume
//! lines (`hide-core`, `engine/own/shell_line.rs`) and the notice a node's
//! pane prints before its shell (`hide-node`), and the word of a Windows
//! command line a program run directly reads back (`windows_argument`), and
//! the path of a file typed into a pane, whoever reads it ([`typed_path`]).
//! Whether a word may stay bare is each caller's own rule; the escaping
//! inside the quotes is decided here.

/// The characters PowerShell reads as a single quote: the ASCII one and the
/// four typographic ones (U+2018 to U+201B), each of which ends a
/// single-quoted string unless doubled.
pub const POWERSHELL_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// The characters PowerShell reads as a double quote: the ASCII one and the
/// three typographic ones (U+201C to U+201E), each of which ends a
/// double-quoted string unless doubled or escaped with `` ` ``.
pub const POWERSHELL_DOUBLE_QUOTES: [char; 4] = ['"', '\u{201C}', '\u{201D}', '\u{201E}'];

impl crate::Syntax {
    /// `value` as one single-quoted word this shell reads back unchanged.
    /// A POSIX shell's `'` closes the string, is written escaped and opens it
    /// again; in PowerShell every character it reads as a single quote is
    /// doubled.
    pub fn single_quoted(self, value: &str) -> String {
        match self {
            Self::Posix => format!("'{}'", value.replace('\'', "'\\''")),
            Self::PowerShell => {
                let mut quoted = String::with_capacity(value.len() + 2);
                quoted.push('\'');
                for character in value.chars() {
                    if POWERSHELL_QUOTES.contains(&character) {
                        quoted.push(character);
                    }
                    quoted.push(character);
                }
                quoted.push('\'');
                quoted
            }
        }
    }
}

/// The most UTF-16 units Windows takes as a process's command line, its
/// terminating null included (`CreateProcessW`); a longer start fails.
pub const WINDOWS_COMMAND_LINE_LIMIT: usize = 32_767;

/// `value` as one word of a Windows command line, as the C runtime's
/// argument parser (`CommandLineToArgvW`'s rules) reads it back: bare when it
/// holds no space, tab, line break or `"`, else in double quotes with each
/// `"` and the backslashes before it, or before the closing quote, escaped.
/// Nothing in it is read by `cmd.exe`'s rules, which a program run directly
/// never meets.
pub fn windows_argument(value: &str) -> String {
    if !value.is_empty()
        && !value
            .chars()
            .any(|ch| matches!(ch, ' ' | '\t' | '\n' | '\x0b' | '"'))
    {
        return value.to_owned();
    }
    let mut quoted = String::from("\"");
    let mut backslashes = 0;
    for ch in value.chars() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        if ch == '"' {
            quoted.push_str(&"\\".repeat(backslashes * 2 + 1));
        } else {
            quoted.push_str(&"\\".repeat(backslashes));
        }
        backslashes = 0;
        quoted.push(ch);
    }
    quoted.push_str(&"\\".repeat(backslashes * 2));
    quoted.push('"');
    quoted
}

/// `path`, an absolute path, as Hide types it into a pane, in quotes. Who
/// reads it is not known: a shell, or an agent whose input takes the text as
/// it is. So the quotes are picked by the path alone, for the system that
/// spells it, a device's included.
///
/// A Windows path stands as it is in double quotes: `\` escapes nothing for
/// PowerShell, cmd.exe or an agent, and Git Bash keeps it before a letter
/// (only a share's leading `\\\\` reads there as one). One that holds a
/// character PowerShell or Git Bash reads inside double quotes (`$`,
/// `` ` ``, a typographic quote) stands in single quotes, so nothing in a
/// file's name ever runs; cmd.exe alone has no such quotes. A path that
/// starts with one `/` is a POSIX shell's double-quoted word.
///
/// The Explorer's drag writes the same text in the page
/// (`terminalPathText` in `web/src/explorerDrag.ts`), and a conversation
/// reads the files of a message back from it (`attachedOf` in
/// `web/src/deskComposer.ts`).
pub fn typed_path(path: &str) -> String {
    if is_windows_path(path) {
        return if path
            .chars()
            .any(|ch| matches!(ch, '$' | '`') || POWERSHELL_DOUBLE_QUOTES.contains(&ch))
        {
            crate::Syntax::PowerShell.single_quoted(path)
        } else {
            format!("\"{path}\"")
        };
    }
    let mut quoted = String::from("\"");
    for ch in path.chars() {
        if matches!(ch, '\\' | '"' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

/// `text` past the paths [`typed_path`] typed before its words, each with
/// the space after it, as the page reads them (`attachedOf` in
/// `web/src/deskComposer.ts`).
pub fn after_typed_paths(text: &str) -> &str {
    let mut rest = text;
    while let Some(after) = after_typed_path(rest) {
        rest = after;
    }
    rest
}

fn after_typed_path(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|ch| matches!(ch, '"' | '\''))?;
    let path = &text[1..];
    if !(path.starts_with('/') || path.starts_with(r"\\") || is_windows_path(path)) {
        return None;
    }
    let mut chars = path.char_indices().peekable();
    let end = loop {
        let (at, ch) = chars.next()?;
        match quote {
            '"' if ch == '\\' => {
                chars.next();
            }
            '"' if ch == '"' => break at + 1,
            // A doubled quote is one of the path's own.
            '\'' if POWERSHELL_QUOTES.contains(&ch)
                && chars.next_if(|(_, next)| *next == ch).is_none() =>
            {
                break at + ch.len_utf8();
            }
            _ => {}
        }
    };
    let rest = &path[end..];
    rest.strip_prefix(' ').or(rest.is_empty().then_some(rest))
}

/// Whether an absolute path is a Windows one, on a drive or a share, in
/// either separator.
fn is_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with(r"\\")
        || path.starts_with("//")
        || (bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':'))
}

#[cfg(test)]
mod tests {
    use super::{after_typed_paths, typed_path, windows_argument};
    use crate::Syntax;

    #[test]
    fn a_windows_argument_escapes_quotes_and_the_backslashes_before_them() {
        assert_eq!(windows_argument("plain"), "plain");
        assert_eq!(windows_argument("%PATH% & ^"), "\"%PATH% & ^\"");
        assert_eq!(windows_argument(""), "\"\"");
        assert_eq!(windows_argument("a\"b"), "\"a\\\"b\"");
        assert_eq!(windows_argument("a\\\"b"), "\"a\\\\\\\"b\"");
        assert_eq!(windows_argument("dir\\ x\\"), "\"dir\\ x\\\\\"");
        assert_eq!(windows_argument("C:\\no space\\"), "\"C:\\no space\\\\\"");
        assert_eq!(windows_argument("C:\\x\\"), "C:\\x\\");
    }

    /// with-hide/hide#4376: the same cases are held for the page's copy in
    /// `web/src/explorerDrag.test.ts`.
    #[test]
    fn a_windows_path_is_typed_as_windows_spells_it_and_nothing_in_a_name_runs() {
        for (path, typed) in [
            (
                r"C:\work\RUNNER~1\한글 it's.png",
                r#""C:\work\RUNNER~1\한글 it's.png""#,
            ),
            ("C:/work/한글 파일.txt", r#""C:/work/한글 파일.txt""#),
            (r"\\server\share\a b.txt", r#""\\server\share\a b.txt""#),
            (r"C:\a\$(calc) `x`.png", r"'C:\a\$(calc) `x`.png'"),
            (r"C:\a\it's $5.png", r"'C:\a\it''s $5.png'"),
            ("C:/a/\u{201C}b\u{201D}.png", "'C:/a/\u{201C}b\u{201D}.png'"),
            ("//wsl$/Ubuntu/a.txt", "'//wsl$/Ubuntu/a.txt'"),
        ] {
            assert_eq!(typed_path(path), typed);
        }
    }

    #[test]
    fn the_words_after_typed_paths_are_read_whatever_the_paths_hold() {
        let paths = [
            "/tmp/한글's $HOME \\\".png",
            r"C:\work\한글 it's.png",
            r"C:\a\it's $5.png",
            "C:/a/\u{201C}b\u{2019}s\u{201D}.png",
            r"\\server\share\a b.txt",
        ];
        let typed: Vec<String> = paths.iter().map(|path| typed_path(path)).collect();
        assert_eq!(
            after_typed_paths(&format!("{} \"말\" 그대로", typed.join(" "))),
            "\"말\" 그대로"
        );
        assert_eq!(after_typed_paths(&typed[0]), "");
        for words in ["그냥 말", "\"말\" 뒤", "\"/tmp/a.png\"뒤", "\"/tmp/열린"] {
            assert_eq!(after_typed_paths(words), words);
        }
    }

    #[test]
    fn a_path_from_the_root_is_a_posix_double_quoted_word() {
        assert_eq!(
            typed_path("/tmp/한글's $HOME `echo` \\\".png"),
            "\"/tmp/한글's \\$HOME \\`echo\\` \\\\\\\".png\""
        );
    }

    #[test]
    fn a_posix_word_keeps_its_apostrophe_outside_the_quotes() {
        assert_eq!(Syntax::Posix.single_quoted("it's"), "'it'\\''s'");
        assert_eq!(Syntax::Posix.single_quoted(""), "''");
    }

    #[test]
    fn a_powershell_string_doubles_every_quote_powershell_reads() {
        assert_eq!(Syntax::PowerShell.single_quoted("it's"), "'it''s'");
        assert_eq!(
            Syntax::PowerShell.single_quoted("it\u{2019}s"),
            "'it\u{2019}\u{2019}s'"
        );
        assert_eq!(
            Syntax::PowerShell.single_quoted("\u{2018}a\u{201B}"),
            "'\u{2018}\u{2018}a\u{201B}\u{201B}'"
        );
    }
}
