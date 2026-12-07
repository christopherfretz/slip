//! Direct Kiln evidence for a namespace's first witness before a written use.

use std::cmp::Ordering::{self, Equal, Greater, Less};

use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_model::Digest;

#[derive(Clone, Copy)]
pub(super) struct Site(Loc);

impl Site {
    pub(super) fn at(loc: Loc) -> Option<Self> {
        loc.is_valid().then_some(Self(loc))
    }
}

pub(super) struct Witness {
    site: Site,
    key: Digest,
}

impl Witness {
    pub(super) fn new(loc: Loc, key: Digest) -> Self {
        Self { site: Site(loc), key }
    }
}

#[cfg_attr(test, derive(Debug, Eq, PartialEq))]
pub(super) enum NamespaceWitness {
    Missing,
    Key(Digest),
    Unordered,
}

/// Replace this interim comparison with Kiln `DeclOrder::locus_order`
/// when WP-4760 is at the pin. Positive distance certifies distinct
/// positions in an entry. Kiln's strict TU comparison certifies positions
/// across entries when their expansion projections retain an order.
pub(super) fn position_order(sm: &SourceManager) -> impl Fn(Site, Site) -> Option<Ordering> + '_ {
    let before = move |a, b| {
        sm.same_entry_distance(a, b).is_some_and(|n| n != 0) || is_before_in_tu(sm, a, b)
    };
    move |Site(a), Site(b)| {
        if before(a, b) {
            Some(Less)
        } else if before(b, a) {
            Some(Greater)
        } else {
            None
        }
    }
}

/// Require a direct certificate against every possible predecessor. This
/// is sound for any consistent comparison oracle. With transitively closed
/// certificates it also finds every uniquely determined answer. Sparse
/// certificates can leave an answer unordered even if every total order
/// consistent with them agrees on it.
pub(super) fn first_before(
    order: &impl Fn(Site, Site) -> Option<Ordering>,
    candidates: &[Witness],
    use_site: Option<Site>,
) -> NamespaceWitness {
    if candidates.is_empty() {
        return NamespaceWitness::Missing;
    }
    let Some(use_site) = use_site else {
        return NamespaceWitness::Unordered;
    };
    let first = candidates
        .iter()
        .filter(|w| order(w.site, use_site) == Some(Less))
        .reduce(|best, w| if order(w.site, best.site) == Some(Less) { w } else { best });
    // The reduction considers only proven predecessors. Any qualifying
    // first witness beats each of those directly, regardless of scan order.
    for w in candidates {
        if !matches!(order(w.site, use_site), Some(Equal | Greater))
            && !first.is_some_and(|f| std::ptr::eq(f, w) || order(f.site, w.site) == Some(Less))
        {
            return NamespaceWitness::Unordered;
        }
    }
    first.map_or(NamespaceWitness::Missing, |w| NamespaceWitness::Key(w.key))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A certificate for a pair is strict in one direction or unknown in
    // both. With four distinct sites this enumerates all such oracles.
    const PAIRS: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
    type Oracle = [[Option<Ordering>; 4]; 4];

    fn matrix(mut code: usize) -> Oracle {
        let mut matrix = [[Some(Equal); 4]; 4];
        for (a, b) in PAIRS {
            let answer = [None, Some(Less), Some(Greater)][code % 3];
            code /= 3;
            matrix[a][b] = answer;
            matrix[b][a] = answer.map(Ordering::reverse);
        }
        matrix
    }

    fn loc(index: usize) -> Loc {
        Loc::from_raw(u32::try_from(index + 1).unwrap())
    }

    fn key(index: usize) -> Digest {
        Digest([u8::try_from(index).unwrap(); 32])
    }

    fn order_of(matrix: &Oracle) -> impl Fn(Site, Site) -> Option<Ordering> + '_ {
        move |Site(a), Site(b)| matrix[a.to_raw() as usize - 1][b.to_raw() as usize - 1]
    }

    fn total_orders() -> impl Iterator<Item = [usize; 4]> {
        (0..4).flat_map(|a| {
            (0..4).filter(move |&b| b != a).flat_map(move |b| {
                (0..4).filter(move |&c| c != a && c != b).map(move |c| {
                    let d = 6 - a - b - c;
                    [a, b, c, d]
                })
            })
        })
    }

    fn consistent_answers(matrix: &Oracle) -> impl Iterator<Item = NamespaceWitness> + '_ {
        total_orders().filter_map(|total| {
            let rank = |site| total.iter().position(|&s| s == site).unwrap();
            PAIRS
                .into_iter()
                .all(|(a, b)| matrix[a][b].is_none_or(|expected| rank(a).cmp(&rank(b)) == expected))
                .then(|| {
                    if total[0] == 3 {
                        NamespaceWitness::Missing
                    } else {
                        NamespaceWitness::Key(key(total[0]))
                    }
                })
        })
    }

    fn transitively_closed(matrix: &Oracle) -> bool {
        (0..4).all(|a| {
            (0..4).all(|b| {
                (0..4).all(|c| {
                    matrix[a][b] != Some(Less)
                        || matrix[b][c] != Some(Less)
                        || matrix[a][c] == Some(Less)
                })
            })
        })
    }

    #[test]
    fn wp333_direct_witness_evidence_is_sound_and_complete_when_closed() {
        let use_site = Site::at(loc(3));
        for code in 0..3_usize.pow(u32::try_from(PAIRS.len()).unwrap()) {
            let matrix = matrix(code);
            let mut answers = consistent_answers(&matrix);
            let Some(first) = answers.next() else { continue };
            let unanimous = answers.all(|answer| answer == first);
            for scan in [[0, 1, 2], [2, 1, 0]] {
                let candidates = scan.map(|i| Witness::new(loc(i), key(i)));
                let actual = first_before(&order_of(&matrix), &candidates, use_site);
                if actual != NamespaceWitness::Unordered {
                    assert!(unanimous, "uncertified witness: {matrix:?}");
                    assert_eq!(actual, first, "{matrix:?}");
                }
                if unanimous && transitively_closed(&matrix) {
                    assert_eq!(actual, first, "closed certificate: {matrix:?}");
                }
            }
        }
    }

    #[test]
    fn wp333_a_chain_without_direct_comparisons_is_unordered() {
        // A < B < C < use has one total order. Only C is certified to
        // precede the use directly, and A and B remain possible predecessors.
        let mut chain = matrix(0);
        for i in 0..3 {
            chain[i][i + 1] = Some(Less);
            chain[i + 1][i] = Some(Greater);
        }
        let candidates = [0, 1, 2].map(|i| Witness::new(loc(i), key(i)));
        assert_eq!(consistent_answers(&chain).collect::<Vec<_>>(), [NamespaceWitness::Key(key(0))]);
        assert_eq!(
            first_before(&order_of(&chain), &candidates, Site::at(loc(3))),
            NamespaceWitness::Unordered
        );
    }

    #[test]
    fn wp333_equal_is_not_before_and_a_missing_use_needs_a_certificate() {
        let candidate = Witness::new(loc(0), key(0));
        let equal = |_, _| Some(Equal);
        let use_site = Site::at(loc(0));
        let candidates = [candidate];
        assert_eq!(first_before(&equal, &candidates, use_site), NamespaceWitness::Missing);
        assert_eq!(first_before(&equal, &candidates, None), NamespaceWitness::Unordered);
        assert_eq!(first_before(&equal, &[], None), NamespaceWitness::Missing);
    }
}
