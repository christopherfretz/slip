//! The rows that differ and that a comparison of the compiled code may decide,
//! with the places where they happened: section 56 of a verify shard
//! (`spec/model.md` §8.15, WP-799). Only a walk with ladders asks for it.

use slip_model::Digest;
use slip_model::differing::DifferingRow;
use slip_model::verdict::{Finding, FindingKind};
use slip_verify::compare::AssertionPair;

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

/// The rows that differ only in what lookups could find, as the pre-image has
/// them: `sets_only`, and of each pair of `assertions` the removed key (WP-877).
pub(super) fn patterns(sets_only: &[Digest], assertions: &[AssertionPair]) -> Vec<Digest> {
    let mut keys = sets_only.to_vec();
    keys.extend(assertions.iter().map(|p| p.gone));
    keys.sort_unstable();
    keys
}

/// The key under which the post-image has the assertion whose `removed` row is
/// `f`; no other row that the comparison may decide is a `removed` one.
fn new_key(f: &Finding, assertions: &[AssertionPair]) -> Option<Digest> {
    let key = f.key.filter(|_| f.kind == FindingKind::Removed)?;
    assertions.iter().find(|p| p.gone == key).map(|p| p.new)
}

/// The keys of `rows` in the post-image, ascending: those of the rows that
/// differ only in what lookups could find (WP-875), and the others.
pub(super) fn by_place(
    rows: &[Finding],
    assertions: &[AssertionPair],
) -> (Vec<Digest>, Vec<Digest>) {
    let (mut sets_only, mut others) = (Vec::new(), Vec::new());
    for f in rows {
        match f.kind {
            FindingKind::Changed => sets_only.extend(f.key),
            FindingKind::Removed => sets_only.extend(new_key(f, assertions)),
            _ => others.extend(f.key),
        }
    }
    sets_only.sort_unstable();
    others.sort_unstable();
    (sets_only, others)
}

/// The section for `rows`, ascending by key. `None` if a side did not walk, or
/// if a row is in neither, or an assertion not in both: then no comparison may
/// decide the observer.
pub(super) fn section(
    rows: &[Finding],
    assertions: &[AssertionPair],
    pre: Option<&Side>,
    post: &Side,
) -> Option<Vec<DifferingRow>> {
    let pre = pre?;
    let row = |f: &Finding| {
        let key = f.key?;
        let pair = f.kind == FindingKind::Removed;
        let new = if pair { new_key(f, assertions)? } else { key };
        let (before, after) = (pre.sites_of(&key), post.sites_of(&new));
        if before.is_none() && after.is_none() || pair && (before.is_none() || after.is_none()) {
            return None;
        }
        let name = post.shown_name(&new).or_else(|| pre.shown_name(&key));
        Some(DifferingRow {
            key,
            kind: f.kind,
            assertion: pair || assertions.iter().any(|p| p.class == key),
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
        assert_eq!(by_place(&rows, &[]), (vec![key(3)], [1, 2, 4].map(key).to_vec()));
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
        let listed = section(&rows[..2], &[], Some(&pre), &post).unwrap();
        let images: Vec<_> = listed.iter().map(|r| (r.pre.is_some(), r.post.is_some())).collect();
        assert_eq!(images, [(true, false), (false, true)]);
        assert_eq!(section(&rows, &[], Some(&pre), &post), None);
        assert_eq!(section(&rows[..2], &[], None, &post), None);
        assert_eq!(section(&[], &[], Some(&pre), &post), None);
    }

    /// An assertion under two keys is one row with its places under each. A
    /// `removed` row that is no such assertion, or one that an image has no place
    /// for, leaves no section.
    #[test]
    fn an_assertion_under_two_keys_is_one_row() {
        let key = |k| Digest([k; 32]);
        let side = |keys: &[(u8, &str)]| {
            let sites = |why: &str| RowSites { unknown: why.into(), ..RowSites::default() };
            Side::of_sites(keys.iter().map(|&(k, why)| (key(k), sites(why))).collect())
        };
        let pairs = [AssertionPair { gone: key(2), new: key(5), class: key(1) }];
        let rows = [finding(FindingKind::Changed, Some(1)), finding(FindingKind::Removed, Some(2))];
        assert_eq!(patterns(&[key(1)], &pairs), [1, 2].map(key));
        assert_eq!(by_place(&rows, &pairs), (vec![key(1), key(5)], vec![]));

        let pre = side(&[(1, "a"), (2, "b")]);
        let post = side(&[(1, "c"), (5, "d")]);
        let listed = section(&rows, &pairs, Some(&pre), &post).unwrap();
        let said: Vec<_> = listed
            .iter()
            .map(|r| {
                let why = |s: &Option<RowSites>| s.as_ref().unwrap().unknown.clone();
                (r.key, r.kind, r.assertion, why(&r.pre), why(&r.post))
            })
            .collect();
        let row = |k, kind, pre: &str, post: &str| (key(k), kind, true, pre.into(), post.into());
        let want = [row(1, FindingKind::Changed, "a", "c"), row(2, FindingKind::Removed, "b", "d")];
        assert_eq!(said, want);

        assert_eq!(section(&rows, &[], Some(&pre), &post), None);
        assert_eq!(section(&rows, &pairs, Some(&side(&[(1, "a")])), &post), None);
        assert_eq!(section(&rows, &pairs, Some(&pre), &side(&[(1, "c")])), None);
    }
}
