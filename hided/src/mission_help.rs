//! One ordered list supplies both the individual topics and the complete guide.
pub(crate) const INDEX: &str = include_str!("../assets/mission/help.md");

macro_rules! topics {
    ($($name:literal),+ $(,)?) => {
        const TOPICS: &[(&str, &str)] = &[
            $(($name, include_str!(concat!("../assets/mission/", $name, ".md")))),+
        ];
        pub const HELP: &str = concat!(
            include_str!("../assets/mission/help.md"),
            $("\n", include_str!(concat!("../assets/mission/", $name, ".md"))),+
        );
    };
}

topics!(
    "commands",
    "prepare",
    "plan",
    "checks",
    "dependencies",
    "approval",
    "review",
    "brief",
    "start",
    "run",
    "gates",
    "health",
    "finish",
    "instructions",
    "merge",
    "report",
    "take",
    "worker",
);

pub(crate) fn page<'a>(mut args: impl Iterator<Item = &'a str>) -> Result<&'static str, String> {
    let Some(topic) = args.next() else {
        return Ok(INDEX);
    };
    if args.next().is_some() {
        return Err(
            "Give one topic from `hide mission help` or use `hide mission help all`.".into(),
        );
    }
    if topic == "all" {
        return Ok(HELP);
    }
    TOPICS
        .iter()
        .find_map(|&(name, body)| (name == topic).then_some(body))
        .ok_or_else(|| format!("Unknown mission help topic {topic:?}. Run `hide mission help`."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_leads_to_every_part_of_the_complete_guide() {
        let index = page(std::iter::empty()).unwrap();
        assert!(index.len() < 4096);
        assert!(!index.contains("```json"));
        let all = page(["all"].into_iter()).unwrap();
        let mut remaining = all.strip_prefix(index).unwrap();
        for &(topic, _) in TOPICS {
            assert!(index.contains(&format!("`{topic}`")));
            let body = page([topic].into_iter()).unwrap();
            assert_eq!(all.matches(body).count(), 1);
            remaining = remaining.trim_start().strip_prefix(body).unwrap();
        }
        assert!(remaining.is_empty());
        for number in 1..=9 {
            assert_eq!(all.matches(&format!("## {number}. ")).count(), 1);
        }
        assert!(page(["plan"].into_iter()).unwrap().contains("```json"));
        for rest in all.split("`hide mission help ").skip(1) {
            let topic = rest.split_once('`').unwrap().0;
            if topic != "<topic>" {
                page([topic].into_iter()).unwrap();
            }
        }
        assert!(page(["unknown"].into_iter()).is_err());
        assert!(page(["all", "worker"].into_iter()).is_err());
    }
}
