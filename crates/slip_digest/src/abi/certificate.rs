//! WP-453. Only Kiln can bound the dependencies of an unavailable set.
//! Exact symbol rows always take the eager path, even if their attribution
//! was inconclusive. A bound cannot suppress comparison of known spellings.
use super::{Selection, TuLinkage};
use slip_kiln::kiln::linkage::Undetermined;
use std::collections::BTreeMap;

pub(super) struct Bounds<'a> {
    rows: BTreeMap<usize, &'a Undetermined>,
    keys: Option<Vec<&'a [u8]>>,
    pre: bool,
}

impl<'a> Bounds<'a> {
    pub(super) fn new(tu: &'a TuLinkage, selection: &'a Selection, pre: bool) -> Self {
        let rows = tu
            .undetermined()
            .iter()
            .filter(|u| u.symbol.is_none())
            .map(|u| (u.entity, u))
            .collect();
        let keys =
            (!selection.incomplete).then(|| selection.subjects.keys().map(AsRef::as_ref).collect());
        Self { rows, keys, pre }
    }

    /// Missing rows, missing mover keys and uncertified bounds can never
    /// establish independence. On the overlay the projection is identity.
    pub(super) fn independent(&self, entity: usize) -> Option<&'a Undetermined> {
        let row = *self.rows.get(&entity)?;
        let keys = self.keys.as_deref()?;
        let bound = if self.pre { &row.original_keys } else { &row.projected_keys };
        (!bound.may_depend_on(keys)).then_some(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_kiln::kiln::linkage::{AttributionUnknown, DependencyBound, LinkageUnknown};
    use std::sync::Arc;

    fn certified(keys: &[&str]) -> DependencyBound {
        DependencyBound::Certified(keys.iter().map(|k| Arc::from(k.as_bytes())).collect())
    }

    #[test]
    fn wp453_unknown_set_requires_a_complete_disjoint_certificate_in_each_space() {
        // Kiln includes the enclosing owner, template primary, and the
        // primary's owner. Any one of these can be the selected mover.
        let original = ["member", "owner", "primary", "primary-owner"];
        let projected = ["x-member", "x-owner", "x-primary", "x-primary-owner"];
        let row = Undetermined {
            entity: 4,
            symbol: None,
            cause: AttributionUnknown::SymbolSet(LinkageUnknown::Identity),
            original_keys: certified(&original),
            projected_keys: certified(&projected),
            original_names: None,
            projected_names: None,
        };
        for (pre, own, other) in [(true, original, projected), (false, projected, original)] {
            let mut bounds = Bounds { rows: BTreeMap::from([(4, &row)]), keys: None, pre };
            assert!(bounds.independent(4).is_none());
            for key in own {
                bounds.keys = Some(vec![key.as_bytes()]);
                assert!(bounds.independent(4).is_none());
            }
            bounds.keys = Some(other.iter().map(|k| k.as_bytes()).collect());
            assert_eq!(bounds.independent(4), Some(&row));
            assert!(bounds.independent(3).is_none());
        }
        let uncertified = Undetermined {
            original_keys: DependencyBound::Uncertified,
            projected_keys: DependencyBound::Uncertified,
            ..row
        };
        for pre in [true, false] {
            let bounds =
                Bounds { rows: BTreeMap::from([(4, &uncertified)]), keys: Some(vec![]), pre };
            assert!(bounds.independent(4).is_none());
        }
    }
}
