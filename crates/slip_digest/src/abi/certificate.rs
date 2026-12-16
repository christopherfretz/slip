//! WP-453. Only Kiln can bound the dependencies of an unavailable set.
//! Exact symbol rows always take the eager path, even if their attribution
//! was inconclusive. A bound cannot suppress comparison of known spellings.
use super::Selection;
use slip_kiln::kiln::linkage::{DependencyBound, Undetermined};
use slip_model::Digest;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Bounds<'a> {
    rows: BTreeMap<usize, &'a Undetermined>,
    keys: Option<Vec<&'a [u8]>>,
    pre: bool,
}

impl<'a> Bounds<'a> {
    pub(super) fn new(rows: &'a [Undetermined], selection: &'a Selection, pre: bool) -> Self {
        let rows = rows.iter().filter(|u| u.symbol.is_none()).map(|u| (u.entity, u)).collect();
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

    /// Mover unit IDs named by a certified dependency bound for `entity`, or
    /// `None` when the bound is uncertified or the selection is incomplete.
    pub(super) fn certified_pins(
        &self,
        entity: usize,
        selection: &Selection,
    ) -> Option<BTreeSet<Digest>> {
        if selection.incomplete {
            return None;
        }
        let row = *self.rows.get(&entity)?;
        let bound = if self.pre { &row.original_keys } else { &row.projected_keys };
        let DependencyBound::Certified(keys) = bound else {
            return None;
        };
        let pins: BTreeSet<Digest> = keys
            .iter()
            .filter_map(|k| selection.subjects.get(k.as_ref()))
            .flatten()
            .copied()
            .collect();
        (!pins.is_empty()).then_some(pins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_kiln::kiln::linkage::{AttributionUnknown, DependencyBound, LinkageUnknown};
    use std::collections::BTreeSet;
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
        let select = |keys: &[&str]| Selection {
            subjects: keys.iter().map(|k| (k.as_bytes().into(), BTreeSet::new())).collect(),
            ..Selection::default()
        };
        let attributed = Undetermined { entity: 3, symbol: Some(0), ..row.clone() };
        let rows = [row.clone(), attributed];
        for (pre, own, other) in [(true, original, projected), (false, projected, original)] {
            let mut incomplete = select(&other);
            incomplete.incomplete = true;
            assert!(Bounds::new(&rows, &incomplete, pre).independent(4).is_none());
            for key in own {
                assert!(Bounds::new(&rows, &select(&[key]), pre).independent(4).is_none());
            }
            let disjoint = select(&other);
            let bounds = Bounds::new(&rows, &disjoint, pre);
            assert_eq!(bounds.independent(4), Some(&row));
            // Uncertain attribution of one known symbol is not an entity
            // certificate. A missing entity cannot be exempted either.
            assert!(bounds.independent(3).is_none());
            assert!(bounds.independent(5).is_none());
        }
        let uncertified = Undetermined {
            original_keys: DependencyBound::Uncertified,
            projected_keys: DependencyBound::Uncertified,
            ..row
        };
        for pre in [true, false] {
            let rows = std::slice::from_ref(&uncertified);
            assert!(Bounds::new(rows, &Selection::default(), pre).independent(4).is_none());
        }
    }
}
