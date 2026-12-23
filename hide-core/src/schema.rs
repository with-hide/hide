//! The JSON Schema of what the core writes, from the types that write it.

use schemars::generate::SchemaSettings;
use schemars::transform::{RecursiveTransform, ReplaceConstValue};
use schemars::{JsonSchema, Schema};
use serde_json::{Value, json};

#[cfg(test)]
mod snapshot;
#[cfg(test)]
pub(crate) use snapshot::words;

/// The schema of `T`, an answer of a command, as the CLI contract spells it.
///
/// `contracts/hide-cli.json` changes no value within a format, and format 2
/// was written by schemars 0.8: what reading the answer would accept, in that
/// version's spelling ([`as_format_2`]). The next format can say what is
/// written instead (#4392).
pub(crate) fn answer_schema<T: JsonSchema>() -> Value {
    SchemaSettings::draft07()
        .with_transform(ReplaceConstValue::default())
        .with_transform(RecursiveTransform(as_format_2))
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

/// Spells one schema as schemars 0.8 did: one line a paragraph, `required`
/// in order, and an unsigned number's least as a decimal with no greatest.
fn as_format_2(schema: &mut Schema) {
    if let Some(Value::String(text)) = schema.get_mut("description") {
        let paragraphs: Vec<String> = text
            .split("\n\n")
            .map(|paragraph| paragraph.trim().replace('\n', " "))
            .collect();
        *text = paragraphs.join("\n\n");
    }
    let unsigned = |format: &str| format.starts_with("uint");
    if schema
        .get("format")
        .and_then(Value::as_str)
        .is_some_and(unsigned)
    {
        schema.insert("minimum".into(), json!(0.0));
        schema.remove("maximum");
    }
    if let Some(Value::Array(names)) = schema.get_mut("required") {
        names.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    }
}

/// The word a value of a wire enum is written as, for the kind of an error or
/// of a log line that carries it: the enum's `serde` rename is the one list.
pub(crate) fn word(value: impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(word)) => word,
        other => panic!("a wire enum is written as a word: {other:?}"),
    }
}

/// The schema of types that write themselves as text of their own form.
macro_rules! written_as_text {
    ($($name:ty),+) => {
        $(#[cfg(test)]
        impl schemars::JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                <String as schemars::JsonSchema>::json_schema(generator)
            }
        })+
    };
}
pub(crate) use written_as_text;
