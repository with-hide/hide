//! The memory pressure of a node's machine, as its operating system judges
//! it (`hide_platform::memory::pressure`), which agent sleep reads to put the
//! longest-idle agent there to sleep, with the memory a new program can have
//! and the machine's memory, which a wait on free memory reads (mission-151).

use serde::{Deserialize, Serialize};

/// [`crate::protocol::Call::MemoryPressure`]'s answer: the level, and where
/// the node read it. A machine that cannot say answers the call with an
/// error, never `Normal`. The sizes, in bytes, are read beside the level
/// (`hide_platform::memory::available`, `total`); one its
/// system cannot give is absent, and so is each from a node before them,
/// whose answer a newer core reads as unread for a wait that names it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PressureAnswer {
    pub level: MemoryPressure,
    pub source: PressureSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
}

impl PressureAnswer {
    /// The level alone, from `source`, with no size read.
    pub fn level(level: MemoryPressure, source: PressureSource) -> Self {
        Self {
            level,
            source,
            available_bytes: None,
            total_bytes: None,
        }
    }
}

/// Where a node read its level: from its operating system, or from the file
/// a test-only variable names, so a run record says which it acted on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureSource {
    System,
    TestFile,
}

impl PressureSource {
    /// The word the wire carries, for a diagnostic.
    pub fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::TestFile => "test_file",
        }
    }
}

/// How pressed a machine's memory is, as its operating system judges it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPressure {
    Normal,
    Warning,
    Critical,
}

impl MemoryPressure {
    /// The word the wire carries, for a diagnostic.
    pub fn code(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// The level a word names, as [`Self::code`] spells it.
    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Normal, Self::Warning, Self::Critical]
            .into_iter()
            .find(|level| level.code() == code)
    }
}

impl From<hide_platform::memory::Pressure> for MemoryPressure {
    fn from(pressure: hide_platform::memory::Pressure) -> Self {
        match pressure {
            hide_platform::memory::Pressure::Normal => Self::Normal,
            hide_platform::memory::Pressure::Warning => Self::Warning,
            hide_platform::memory::Pressure::Critical => Self::Critical,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MemoryPressure, PressureAnswer, PressureSource};

    #[test]
    fn each_level_crosses_the_wire_as_its_word() {
        for level in [
            MemoryPressure::Normal,
            MemoryPressure::Warning,
            MemoryPressure::Critical,
        ] {
            let wire = serde_json::to_value(level).unwrap();
            assert_eq!(wire, serde_json::json!(level.code()));
            assert_eq!(MemoryPressure::from_code(level.code()), Some(level));
            assert_eq!(
                serde_json::from_value::<MemoryPressure>(wire).unwrap(),
                level
            );
        }
        assert_eq!(MemoryPressure::from_code("low"), None);
        for source in [PressureSource::System, PressureSource::TestFile] {
            let answer = PressureAnswer::level(MemoryPressure::Warning, source);
            let wire = serde_json::to_value(answer).unwrap();
            assert_eq!(
                wire,
                serde_json::json!({"level": "warning", "source": source.code()})
            );
            assert_eq!(
                serde_json::from_value::<PressureAnswer>(wire).unwrap(),
                answer
            );
        }
    }

    /// The sizes cross the wire beside the level, and an answer from a node
    /// before them reads with none.
    #[test]
    fn the_sizes_cross_the_wire_and_an_older_answer_has_none() {
        let answer = PressureAnswer {
            available_bytes: Some(3 << 30),
            total_bytes: Some(16 << 30),
            ..PressureAnswer::level(MemoryPressure::Normal, PressureSource::System)
        };
        let wire = serde_json::to_value(answer).unwrap();
        assert_eq!(wire["available_bytes"], 3_u64 << 30);
        assert_eq!(
            serde_json::from_value::<PressureAnswer>(wire).unwrap(),
            answer
        );
        let older: PressureAnswer =
            serde_json::from_value(serde_json::json!({"level": "normal", "source": "system"}))
                .unwrap();
        assert_eq!(older.available_bytes, None);
        assert_eq!(older.total_bytes, None);
    }
}
