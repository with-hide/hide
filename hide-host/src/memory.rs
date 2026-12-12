//! The machine's memory pressure, as the node answers it
//! (`Call::MemoryPressure`), for the core's agent sleep, with the memory a
//! new program can have and the machine's memory, for a wait on free memory
//! (mission-151).

use std::sync::atomic::{AtomicBool, Ordering};

use hide_node_link::memory::{MemoryPressure, PressureAnswer, PressureSource};

use crate::error::{ErrorCode, HostError, HostResult};

/// Test-only: the path of a file answered in place of the system's reading,
/// read at every answer, so an isolated candidate's memory can change while
/// it runs. It holds words separated by spaces: the level (`normal`,
/// `warning` or `critical`, bare or as `level=<word>`), and optionally
/// `available_gb=<n>` and `total_gb=<n>` in GB of 2^30 bytes. A size it leaves out is not read, but for the total, which is the
/// machine's. An unreadable file, no level or another word is a failed read,
/// as a system that cannot say is. The registry entry is
/// `hided::env::HIDE_TEST_MEMORY_PRESSURE_FILE`.
pub const TEST_PRESSURE_FILE: &str = "HIDE_TEST_MEMORY_PRESSURE_FILE";

/// Whether the memory available failed to read and was logged, so a system
/// that cannot give it logs once per process, not every 15 seconds.
static AVAILABLE_LOGGED: AtomicBool = AtomicBool::new(false);

/// The level now and the sizes beside it, and where they were read: the test
/// file's when one is named, else the system's. The level is the answer: a
/// level that cannot be read fails it, while a size that cannot be read is
/// left out and logged.
pub fn pressure() -> HostResult<PressureAnswer> {
    match std::env::var_os(TEST_PRESSURE_FILE) {
        Some(path) => from_file(std::path::Path::new(&path)),
        None => {
            let level = hide_platform::memory::pressure().map_err(|error| {
                let code = if error.kind() == std::io::ErrorKind::Unsupported {
                    ErrorCode::Unsupported
                } else {
                    ErrorCode::Io
                };
                HostError::new(code, format!("memory pressure could not be read: {error}"))
            })?;
            Ok(PressureAnswer {
                available_bytes: size(
                    hide_platform::memory::available(),
                    "available",
                    &AVAILABLE_LOGGED,
                ),
                total_bytes: hide_platform::memory::total().ok(),
                ..PressureAnswer::level(MemoryPressure::from(level), PressureSource::System)
            })
        }
    }
}

fn size(read: std::io::Result<u64>, what: &str, logged: &AtomicBool) -> Option<u64> {
    match read {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            if !logged.swap(true, Ordering::Relaxed) {
                hide_platform::diagnostic!(serde_json::json!({
                    "component": "node", "kind": "memory.size_unread",
                    "size": what, "message": error.to_string(),
                }));
            }
            None
        }
    }
}

const GB: f64 = (1_u64 << 30) as f64;

fn from_file(path: &std::path::Path) -> HostResult<PressureAnswer> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        HostError::io(
            &error,
            format!("{TEST_PRESSURE_FILE} names {}: {error}", path.display()),
        )
    })?;
    read_file(&text).map_err(|what| {
        HostError::new(
            ErrorCode::Io,
            format!("{TEST_PRESSURE_FILE} holds {:?}: {what}", text.trim()),
        )
    })
}

/// The test file's words as an answer, its total the machine's when it
/// names none.
fn read_file(text: &str) -> Result<PressureAnswer, String> {
    let mut level = None;
    let mut answer = PressureAnswer::level(MemoryPressure::Normal, PressureSource::TestFile);
    let mut total = None;
    for word in text.split_whitespace() {
        let (key, value) = word.split_once('=').unwrap_or(("level", word));
        let gb = || -> Result<u64, String> {
            value
                .parse::<f64>()
                .ok()
                .filter(|gb| gb.is_finite() && *gb >= 0.0)
                .map(|gb| (gb * GB).round() as u64)
                .ok_or_else(|| format!("{key} is not a size in GB"))
        };
        match key {
            "level" => {
                level = Some(
                    MemoryPressure::from_code(value)
                        .ok_or("the level is not normal, warning or critical")?,
                )
            }
            "available_gb" => answer.available_bytes = Some(gb()?),
            "total_gb" => total = Some(gb()?),
            _ => return Err(format!("{key} is not a word it takes")),
        }
    }
    answer.level = level.ok_or("no level")?;
    answer.total_bytes = total.or_else(|| hide_platform::memory::total().ok());
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_file_answers_its_level_and_anything_else_is_a_failed_read() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("pressure");
        std::fs::write(&file, "warning\n").unwrap();
        let answer = from_file(&file).unwrap();
        assert_eq!(answer.level, MemoryPressure::Warning);
        assert_eq!(answer.source, PressureSource::TestFile);
        assert_eq!(answer.available_bytes, None);
        std::fs::write(&file, "critical").unwrap();
        assert_eq!(from_file(&file).unwrap().level, MemoryPressure::Critical);
        std::fs::write(&file, "low").unwrap();
        assert!(from_file(&file).is_err());
        assert!(from_file(&folder.path().join("missing")).is_err());
    }

    #[test]
    fn the_test_file_carries_the_sizes_in_gb() {
        let answer = read_file("level=normal available_gb=3.5 total_gb=16\n").unwrap();
        assert_eq!(answer.level, MemoryPressure::Normal);
        assert_eq!(answer.available_bytes, Some(3_758_096_384));
        assert_eq!(answer.total_bytes, Some(16 << 30));
        for refused in [
            "available_gb=3",
            "normal available_gb=-1",
            "normal available_gb=many",
            "normal swap_used_gb=1",
            "level=low",
        ] {
            assert!(read_file(refused).is_err(), "{refused}");
        }
    }
}
