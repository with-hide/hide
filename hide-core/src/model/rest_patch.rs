//! The changed rows of the lists that carry a row per pane, project or device
//! (ADR 0009, Changed rows): one agent's state change names its few rows
//! instead of sending those lists whole again.
//!
//! A patch is computed between the two states of one connection, the one it
//! was last sent and the current one, so nothing in the runtime counts rows.
//! It runs on a transport worker, after both states left the runtime.
//! No patched field holds an `f32`: as a JSON value it would gain digits its
//! text does not have, and the reader would differ from one sent it whole.
use super::rest::RestSections;
use serde::Serialize;
use serde_json::{Map, Value, to_value};
use std::sync::Arc;

/// The fields a list's rows are told apart by, first match first. A list
/// whose rows do not all carry one of them, each its own, is sent whole, so a
/// key missing here costs bytes and never a wrong row.
const ROW_KEYS: [&str; 5] = ["pane_id", "id", "root", "group", "target_id"];

/// What changed in the patched fields since the state at revision `base`.
/// Each field holds one step: `{"to": value}` replaces, `{"in": {name: step},
/// "drop": [name]}` changes an object's fields, and `{"key": field, "rows":
/// {id: step}, "order": [id]}` changes a list's rows, `order` present when
/// rows came, went or moved.
#[derive(Debug, Serialize)]
pub struct RestPatch {
    pub base: u64,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub navigator: Map<String, Value>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub status: Map<String, Value>,
}

/// The patched fields, named once: the same list says what a patch reads and
/// what `rest` beside it leaves out.
macro_rules! patched {
    ($($group:ident: [$($field:ident),+]),+) => {
        impl RestPatch {
            /// `None` when no patched field differs on the wire.
            pub fn between(
                base: u64,
                before: &RestSections,
                after: &RestSections,
            ) -> Result<Option<Self>, serde_json::Error> {
                $(
                    let mut $group = Map::new();
                    $({
                        let (before, after) = (&before.$group.$field, &after.$group.$field);
                        // A field no capture changed keeps its allocation.
                        if !Arc::ptr_eq(&before.value, &after.value)
                            && let Some(step) = step(&to_value(before)?, &to_value(after)?)
                        {
                            $group.insert(stringify!($field).to_owned(), step);
                        }
                    })+
                )+
                let changed = $(!$group.is_empty())||+;
                Ok(changed.then_some(Self { base, $($group),+ }))
            }

            /// Whether a field of `navigator` or `status` travels as a patch.
            pub(super) fn carries(field: &str) -> bool {
                [$($(stringify!($field)),+),+].contains(&field)
            }
        }
    };
}

patched!(navigator: [workspaces, agents, devices, agent_scope], status: [remote]);

/// What turns `before` into `after`, or `None` when they are the same.
pub fn step(before: &Value, after: &Value) -> Option<Value> {
    match (before, after) {
        (Value::Object(before), Value::Object(after)) => fields(before, after),
        (Value::Array(before), Value::Array(after)) => {
            if before == after {
                return None;
            }
            Some(rows(before, after).unwrap_or_else(|| replaced(after.clone().into())))
        }
        _ => (before != after).then(|| replaced(after.clone())),
    }
}

fn replaced(value: Value) -> Value {
    Value::Object(Map::from_iter([("to".to_owned(), value)]))
}

fn fields(before: &Map<String, Value>, after: &Map<String, Value>) -> Option<Value> {
    let mut patch = Map::new();
    let changed: Map<String, Value> = after
        .iter()
        .filter_map(|(name, value)| {
            let step = match before.get(name) {
                Some(kept) => step(kept, value)?,
                None => replaced(value.clone()),
            };
            Some((name.clone(), step))
        })
        .collect();
    let dropped: Vec<Value> = before
        .keys()
        .filter(|name| !after.contains_key(*name))
        .map(|name| Value::from(name.as_str()))
        .collect();
    if !changed.is_empty() {
        patch.insert("in".to_owned(), changed.into());
    }
    if !dropped.is_empty() {
        patch.insert("drop".to_owned(), dropped.into());
    }
    (!patch.is_empty()).then(|| patch.into())
}

/// The rows' ids by `key`, or `None` when a row has none or two share one.
fn ids<'a>(rows: &'a [Value], key: &str) -> Option<Vec<&'a str>> {
    let ids: Vec<&str> = rows
        .iter()
        .map(|row| row.get(key)?.as_str())
        .collect::<Option<_>>()?;
    let distinct: std::collections::HashSet<&&str> = ids.iter().collect();
    (distinct.len() == ids.len()).then_some(ids)
}

/// The changed rows of a list both states know by one key, or `None` when
/// they do not and the list is replaced.
fn rows(before: &[Value], after: &[Value]) -> Option<Value> {
    if before.is_empty() || after.is_empty() {
        return None;
    }
    let (key, was, now) = ROW_KEYS
        .iter()
        .find_map(|key| Some((*key, ids(before, key)?, ids(after, key)?)))?;
    let kept: std::collections::HashMap<&str, &Value> = was.iter().copied().zip(before).collect();
    let changed: Map<String, Value> = now
        .iter()
        .zip(after)
        .filter_map(|(id, row)| {
            let step = match kept.get(id) {
                Some(kept) => step(kept, row)?,
                None => replaced(row.clone()),
            };
            Some(((*id).to_owned(), step))
        })
        .collect();
    let mut patch = Map::from_iter([("key".to_owned(), Value::from(key))]);
    if !changed.is_empty() {
        patch.insert("rows".to_owned(), changed.into());
    }
    if was != now {
        patch.insert("order".to_owned(), now.into());
    }
    Some(patch.into())
}

#[cfg(test)]
#[path = "rest_patch_tests.rs"]
mod tests;
