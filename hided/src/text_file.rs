//! A text a command is given in a file rather than on its line
//! (`--body-file`, `--brief-file`, `--file`): the one form that carries
//! quotes, line breaks and any script through every shell, Windows PowerShell
//! 5.1 included, which starts a program without the double quotes of its
//! arguments. The file is read in the caller's account.

use std::io::Read;

/// The longest text taken, in bytes of UTF-8: past every plan, report and
/// letter, whose own limits their commands keep.
const LIMIT: usize = 96 * 1024;

/// What the file at `path` says, its lines ended by LF alone.
///
/// It is read as UTF-8, or as what Windows PowerShell 5.1 writes: UTF-8 after
/// a byte order mark (`Set-Content -Encoding utf8`) and UTF-16 (`>` and
/// `Out-File`), told by its mark. Any other bytes are refused rather than
/// guessed: a file in the account's code page, which is what `Set-Content`
/// writes there with no `-Encoding`, does not say so.
pub fn read(path: &str) -> Result<String, String> {
    // UTF-16 takes at most twice the bytes of the same text in UTF-8, and
    // its mark two more.
    const MOST: usize = 2 * LIMIT + 2;
    let too_large = || format!("{path} is larger than {LIMIT} bytes");
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MOST as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("{path} could not be read: {error}"))?;
    if bytes.len() > MOST {
        return Err(too_large());
    }
    let text = decoded(&bytes).ok_or_else(|| {
        format!(
            "{path} is not UTF-8 text; write it as UTF-8, in Windows PowerShell with Set-Content -Encoding utf8"
        )
    })?;
    if text.len() > LIMIT {
        return Err(too_large());
    }
    Ok(text.replace("\r\n", "\n"))
}

fn decoded(bytes: &[u8]) -> Option<String> {
    let utf8 = |bytes: &[u8]| std::str::from_utf8(bytes).ok().map(str::to_owned);
    match bytes {
        [0xEF, 0xBB, 0xBF, text @ ..] => utf8(text),
        [0xFF, 0xFE, text @ ..] if text.len().is_multiple_of(2) => {
            let units: Vec<u16> = text
                .chunks_exact(2)
                .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
                .collect();
            String::from_utf16(&units).ok()
        }
        text => utf8(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "The test \"a b\" fails: say \"no\"\n두 번째 줄 `$x` 'y'\n";

    fn written(bytes: &[u8]) -> Result<String, String> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("letter.md");
        std::fs::write(&path, bytes).unwrap();
        read(path.to_str().unwrap())
    }

    /// The bytes are what the .NET encodings behind Windows PowerShell's
    /// `-Encoding utf8` and `-Encoding unicode` write; the real program
    /// writes them in `hided/tests/it/letter_body.rs`.
    #[test]
    fn a_text_reads_the_same_in_each_form_a_shell_writes_it() {
        let crlf = TEXT.replace('\n', "\r\n");
        let marked = |mark: &[u8], text: Vec<u8>| [mark, &text].concat();
        let utf16 = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for (form, bytes) in [
            ("UTF-8", TEXT.as_bytes().to_vec()),
            ("UTF-8 with CRLF", crlf.clone().into_bytes()),
            (
                "UTF-8 after a mark",
                marked(b"\xEF\xBB\xBF", crlf.clone().into_bytes()),
            ),
            ("UTF-16 after a mark", marked(b"\xFF\xFE", utf16(&crlf))),
        ] {
            assert_eq!(written(&bytes).as_deref(), Ok(TEXT), "{form}");
        }
    }

    #[test]
    fn bytes_of_no_named_form_and_a_text_too_long_are_refused() {
        // "한글" in code page 949, a Korean Windows' own.
        let refused = written(b"\xC7\xD1\xB1\xDB").unwrap_err();
        assert!(refused.contains("is not UTF-8 text"), "{refused}");
        assert_eq!(
            written(&vec![b'x'; LIMIT]).map(|text| text.len()),
            Ok(LIMIT)
        );
        for long in [vec![b'x'; LIMIT + 1], vec![b'x'; 3 * LIMIT]] {
            let refused = written(&long).unwrap_err();
            assert!(refused.contains("is larger than"), "{refused}");
        }
    }
}
