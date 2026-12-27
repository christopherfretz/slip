//! The rows that differ and that a comparison of the compiled code may decide,
//! with the places where they happened: section 56 of a verify shard
//! (`spec/model.md` §8.15, WP-799). Only a walk with ladders asks for it.

use slip_model::Digest;
use slip_model::differing::DifferingRow;
use slip_model::verdict::{Finding, FindingKind};

use crate::locate::Side;

/// The keys of the findings that [`slip_verify::outcome::undecided`] can leave
/// to the comparison, sorted, no duplicates. The pre-image's walk asks for
/// all: which of them differ is known only later.
pub(super) fn candidates(findings: &[Finding]) -> Vec<Digest> {
    let open = findings.iter().filter(|f| {
        matches!(
            f.kind,
            FindingKind::DerivedChanged
                | FindingKind::DerivedIndeterminate
                | FindingKind::Indeterminate
        )
    });
    let mut keys: Vec<Digest> = open.filter_map(|f| f.key).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// The section for `rows`, ascending by key. `None` if a side did not walk, or
/// if a row is in neither: then no comparison may decide the observer.
pub(super) fn section(
    rows: &[Finding],
    pre: Option<&Side>,
    post: &Side,
) -> Option<Vec<DifferingRow>> {
    let pre = pre?;
    let row = |f: &Finding| {
        let key = f.key?;
        let (before, after) = (pre.sites_of(&key), post.sites_of(&key));
        if before.is_none() && after.is_none() {
            return None;
        }
        let name = post.shown_name(&key).or_else(|| pre.shown_name(&key));
        Some(DifferingRow {
            key,
            kind: f.kind,
            file: f.file.clone(),
            name: name.unwrap_or_default().to_owned(),
            pre: before.cloned(),
            post: after.cloned(),
        })
    };
    let rows = rows.iter().map(row).collect::<Option<Vec<_>>>()?;
    (!rows.is_empty()).then_some(rows)
}
