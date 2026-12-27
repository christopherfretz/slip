//! WP-819 and WP-857, a TRIAL behind `SLIP_TRIAL_REACH_HOLDS=1`. When a class
//! stays, the free functions that are found only through it are proposed to
//! stay with it, and so are those that a use finds only from inside what stays
//! (`Physical::reach_group`). It is a proposal like any other stay: the judge
//! decides about the image. The unit that makes the rule permanent removes the
//! variable.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::json::Value;
use slip_model::migrate::UnitRef;
use slip_reduce::fold::Physical;

use super::json_obj;

/// The environment variable that turns the trial on (`1`). With any other
/// value, or none, the engine runs as it does without this module.
pub(super) const ENV: &str = "SLIP_TRIAL_REACH_HOLDS";

/// Why such a unit stays, wherever the run lists its stays.
pub(super) const REASON: &str = "reach";

/// How often the units of one plan were folded until no function joined them.
pub(super) const FOLDS: &str = "reach_folds";

pub(super) fn enabled() -> bool {
    std::env::var_os(ENV).is_some_and(|v| v == "1")
}

/// The report of a group: each function, and what stays and finds it (`from`):
/// the bringers, or the unit that holds the use for ordinary lookup. The
/// recorded rows do not name one that is no unit of the namespace.
pub(super) fn rows(held: &BTreeMap<Digest, BTreeSet<UnitRef>>, table: &Physical) -> Vec<Value> {
    let name = |key: &Digest| table.label(key).map_or(Value::Null, |name| Value::Str(name.into()));
    let bringer = |unit: &UnitRef| match unit {
        UnitRef::Keyed(key) => table.label(key).map_or_else(|| key.to_string(), str::to_owned),
        UnitRef::Pinned => "(a unit without a key)".to_owned(),
        UnitRef::Fixed => "(outside the namespace)".to_owned(),
    };
    let rows = held.iter().map(|(key, bringers)| {
        // Sorted by name: a key can have the path of the tree in it.
        let from: BTreeSet<_> = bringers.iter().map(bringer).collect();
        json_obj(vec![
            ("key", Value::Str(key.to_string())),
            ("name", name(key)),
            ("reason", Value::Str(REASON.into())),
            ("from", Value::Array(from.into_iter().map(Value::Str).collect())),
        ])
    });
    rows.collect()
}
