//! A wait on free memory (mission-151) in its two forms: `{"memory": true}`,
//! met while the machine's memory pressure is normal, and `{"memory":
//! "4GB"}`, which also needs that much memory available. The reading it is
//! judged against is the core's (`memory_pressure::PressureReading::judge`).

#[cfg(test)]
use schemars::JsonSchema;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One GB as Activity Monitor and Task Manager show it: 2^30 bytes.
pub const GB_BYTES: u64 = 1 << 30;
/// The largest size a wait names: no machine that runs Hide has more.
const MAX_GB: u32 = 1_000_000;

/// A size as a person writes it, `4GB` or `1.5GB`: above 0, at most two
/// decimals, in GB of 2^30 bytes. Kept in hundredths, so a target stays `Eq`
/// and prints back as written.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Gb(u32);

/// What a size that is not one is refused with: the form it takes.
pub const GB_FORM: &str = "a size above 0 in GB with at most two decimals, such as 4GB or 1.5GB";

impl Gb {
    /// The size `text` writes, `<number>GB`, or none.
    pub fn parse(text: &str) -> Option<Self> {
        let number = text.strip_suffix("GB")?;
        let digits =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        let (whole, part) = match number.split_once('.') {
            None => (number, ""),
            Some((whole, part)) if part.len() <= 2 && digits(part) => (whole, part),
            Some(_) => return None,
        };
        if !digits(whole) {
            return None;
        }
        let whole: u32 = whole.parse().ok().filter(|whole| *whole <= MAX_GB)?;
        let part: u32 = format!("{part:0<2}").parse().ok()?;
        let hundredths = whole * 100 + part;
        (hundredths > 0 && hundredths <= MAX_GB * 100).then_some(Self(hundredths))
    }

    /// `bytes` as a size, its hundredths rounded down: what a machine of
    /// that much memory has, written as a size is.
    pub fn of_bytes(bytes: u64) -> Self {
        let hundredths = bytes.saturating_mul(100) / GB_BYTES;
        Self(
            u32::try_from(hundredths)
                .unwrap_or(u32::MAX)
                .min(MAX_GB * 100),
        )
    }

    pub fn bytes(self) -> u64 {
        u64::from(self.0) * GB_BYTES / 100
    }
}

impl fmt::Display for Gb {
    /// `4GB`, `1.5GB` or `0.25GB`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (whole, part) = (self.0 / 100, self.0 % 100);
        match part {
            0 => write!(f, "{whole}GB"),
            part if part.is_multiple_of(10) => write!(f, "{whole}.{}GB", part / 10),
            part => write!(f, "{whole}.{part:02}GB"),
        }
    }
}

/// What a wait on free memory asks of its machine: normal memory pressure,
/// and with a size, that much memory available too. Written `true` or the
/// size, `"4GB"`, in a plan, the store and on the wire.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct MemoryAsk {
    pub available: Option<Gb>,
}

impl MemoryAsk {
    /// The ask in a few words, as `hide wait list`, `hide mission show` and
    /// a notice name it: `free memory`, or `free memory · 4GB available`.
    pub fn words(self) -> String {
        match self.available {
            None => "free memory".to_owned(),
            Some(size) => format!("free memory · {size} available"),
        }
    }
}

impl Serialize for MemoryAsk {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.available {
            None => serializer.serialize_bool(true),
            Some(size) => serializer.collect_str(&size),
        }
    }
}

#[cfg(test)]
impl JsonSchema for MemoryAsk {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "MemoryAsk".into()
    }

    /// `true`, or the size as it is written.
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({"anyOf": [{"const": true}, {"type": "string"}]})
    }
}

impl<'de> Deserialize<'de> for MemoryAsk {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Flag(bool),
            Size(String),
        }
        match Written::deserialize(deserializer)? {
            Written::Flag(true) => Ok(Self::default()),
            Written::Flag(false) => Err(serde::de::Error::custom(format!(
                "a memory wait is true, or {GB_FORM}"
            ))),
            Written::Size(text) => Gb::parse(&text)
                .map(|size| Self {
                    available: Some(size),
                })
                .ok_or_else(|| serde::de::Error::custom(format!("{text:?} is not {GB_FORM}"))),
        }
    }
}

/// The value of a machine's reading a memory wait could not read.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MemoryUnread"))]
pub enum MemoryValue {
    /// The pressure level (a Linux without PSI), which every memory wait
    /// needs.
    Level,
    /// The memory available, which a sized wait needs (a node before it).
    Available,
}

impl MemoryValue {
    pub fn key(self) -> &'static str {
        match self {
            Self::Level => "level",
            Self::Available => "available",
        }
    }

    /// The value in words, for `hide wait list` and `hide mission show`.
    pub fn words(self) -> &'static str {
        match self {
            Self::Level => "memory pressure",
            Self::Available => "available memory",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_size_is_a_positive_number_of_gb_with_two_decimals_at_most() {
        for (written, bytes) in [("4GB", 4 << 30), ("1.5GB", 3 << 29), ("0.25GB", 1 << 28)] {
            let size = Gb::parse(written).unwrap();
            assert_eq!(size.to_string(), written);
            assert_eq!(size.bytes(), bytes);
        }
        assert_eq!(Gb::parse("2.50GB").unwrap().to_string(), "2.5GB");
        assert_eq!(Gb::of_bytes(16 << 30).to_string(), "16GB");
        assert_eq!(Gb::of_bytes((16 << 30) - 1).to_string(), "15.99GB");
        for refused in [
            "4",
            "4gb",
            "4 GB",
            "0GB",
            "0.00GB",
            "1.234GB",
            "-1GB",
            ".5GB",
            "5.GB",
            "1e3GB",
            "GB",
            "2000000GB",
        ] {
            assert_eq!(Gb::parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn an_ask_is_written_true_or_its_size() {
        let plain: MemoryAsk = serde_json::from_value(json!(true)).unwrap();
        assert_eq!(
            (plain, serde_json::to_value(plain).unwrap()),
            (MemoryAsk::default(), json!(true))
        );
        assert_eq!(plain.words(), "free memory");
        let sized: MemoryAsk = serde_json::from_value(json!("4GB")).unwrap();
        assert_eq!(serde_json::to_value(sized).unwrap(), json!("4GB"));
        assert_eq!(sized.words(), "free memory · 4GB available");
        for refused in [json!(false), json!("4")] {
            let error = serde_json::from_value::<MemoryAsk>(refused.clone()).unwrap_err();
            assert!(
                error.to_string().contains("such as 4GB or 1.5GB"),
                "{refused}: {error}"
            );
        }
        for refused in [json!({}), json!(4), json!({"available_gb_min": 4})] {
            assert!(
                serde_json::from_value::<MemoryAsk>(refused.clone()).is_err(),
                "{refused}"
            );
        }
    }
}
