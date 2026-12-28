//! The rows that differ and that a comparison of the compiled code may decide,
//! with the places where they happened: section 56 of a verify shard
//! (`spec/model.md` §8.15, WP-799). Only a walk with ladders asks for it.

use slip_model::Digest;
use slip_model::differing::DifferingRow;
use slip_model::verdict::{Finding, FindingKind};

use crate::locate::Side;

/// The keys of the findings that [`slip_verify::outcome::undecided`] can leave
/// to the comparison, sorted, no duplicates. The pre-image's walk asks for
/// all: which of them differ is known only later. A `changed` one is left to
/// it only where it is one of `Comparison::sets_only`, which the walk is given
/// apart from these.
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

/// The keys of `rows`, which are ascending by key: those of the `changed`
/// ones, which differ only in what lookups could find (WP-875), and the others.
pub(super) fn by_place(rows: &[Finding]) -> (Vec<Digest>, Vec<Digest>) {
    let (sets_only, others): (Vec<_>, Vec<_>) =
        rows.iter().partition(|f| f.kind == FindingKind::Changed);
    let keys = |of: Vec<&Finding>| of.iter().filter_map(|f| f.key).collect();
    (keys(sets_only), keys(others))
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

#[cfg(test)]
mod tests {
    use slip_model::differing::RowSites;

    use super::*;

    fn finding(kind: FindingKind, key: Option<u8>) -> Finding {
        let key = key.map(|k| Digest([k; 32]));
        let (file, name) = (b"/s/a.h".to_vec(), "f<int>".to_owned());
        Finding { kind, key, file, pre: None, post: None, name, location: None }
    }

    /// Every row that the comparison may decide is asked for, once, and nothing
    /// that refuses by itself.
    #[test]
    fn the_rows_that_a_walk_is_asked_for() {
        let found = [
            finding(FindingKind::DerivedIndeterminate, Some(4)),
            finding(FindingKind::Changed, Some(3)),
            finding(FindingKind::DerivedChanged, Some(2)),
            finding(FindingKind::Indeterminate, Some(1)),
            finding(FindingKind::DerivedChanged, Some(2)),
            finding(FindingKind::DerivedChanged, None),
        ];
        assert_eq!(candidates(&found), [1, 2, 4].map(|k| Digest([k; 32])));
        let mut rows = found[..4].to_vec();
        rows.sort_by_key(|f| f.key);
        let key = |k| Digest([k; 32]);
        assert_eq!(by_place(&rows), (vec![key(3)], [1, 2, 4].map(key).to_vec()));
    }

    /// A row in one image is listed. With one that no image has there is no
    /// section, and so no comparison that could accept the reader.
    #[test]
    fn a_row_that_no_image_has_leaves_no_section() {
        let side = |keys: &[u8]| {
            let sites = RowSites { unknown: "place/none".into(), ..RowSites::default() };
            Side::of_sites(keys.iter().map(|&k| (Digest([k; 32]), sites.clone())).collect())
        };
        let (pre, post) = (side(&[1]), side(&[2]));
        let rows = [1, 2, 3].map(|k| finding(FindingKind::DerivedChanged, Some(k)));
        let listed = section(&rows[..2], Some(&pre), &post).unwrap();
        let images: Vec<_> = listed.iter().map(|r| (r.pre.is_some(), r.post.is_some())).collect();
        assert_eq!(images, [(true, false), (false, true)]);
        assert_eq!(section(&rows, Some(&pre), &post), None);
        assert_eq!(section(&rows[..2], None, &post), None);
        assert_eq!(section(&[], Some(&pre), &post), None);
    }
}
