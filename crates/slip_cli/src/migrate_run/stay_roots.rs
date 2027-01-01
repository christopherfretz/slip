//! WP-1068 (`spec/landed/migrate/WP-1068.md`): the fields of the summary for the stays
//! that have a rule of their own.

use slip_reduce::fold::FoldOutput;

use super::{Value, json_obj, json_u64, stay_rule_name};

/// How many roots the summary has.
const LISTED: usize = 50;

/// The fields for `fold`, null if there is none that kept its ties.
pub(super) fn summary(fold: Option<&FoldOutput>) -> [(&'static str, Value); 3] {
    let of = fold.and_then(FoldOutput::stay_roots);
    let count = |n: Option<usize>| n.map_or(Value::Null, |n| json_u64(n as u64));
    let rows = of.as_ref().map_or(Value::Null, |of| {
        let row = |root: &slip_reduce::fold::StayRoot<'_>| {
            json_obj(vec![
                ("name", Value::Str(root.why.name.clone())),
                ("rule", Value::Str(root.why.rule.map_or("-", stay_rule_name).into())),
                ("arm", Value::Str(root.why.arm.clone())),
                ("followers", json_u64(root.followers)),
            ])
        };
        Value::Array(of.roots.iter().take(LISTED).map(row).collect())
    });
    [
        ("stay_roots", rows),
        ("stay_roots_total", count(of.as_ref().map(|of| of.roots.len()))),
        ("stay_followers_total", count(of.as_ref().map(|of| of.followers.len()))),
    ]
}
