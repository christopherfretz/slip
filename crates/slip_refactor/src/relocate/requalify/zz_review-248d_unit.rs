//! zz: review-248d unit probes (WP-248 FR3 re-check d): `spell_toward` on hand-built
//! views. Kiln does not specify the order of a found set (§18.12.3), so the
//! outcome must not depend on it.

use slip_kiln::kiln::ast::ids::DeclId;

use super::super::world::Side;
use super::{Proposal, spell_toward};

const A: DeclId = DeclId::new(50);
const B: DeclId = DeclId::new(60);

/// Fails on purpose at 726e06210: two holding namespaces and one declaration held by
/// no namespace give `ViewSplit` in one order and `None` in another.
#[test]
fn zz_spell_toward_none_and_split_order_independent() {
    let orders: [[Option<DeclId>; 3]; 3] =
        [[Some(A), Some(B), None], [None, Some(A), Some(B)], [Some(A), None, Some(B)]];
    let outs: Vec<Proposal> = orders.iter().map(|o| spell_toward(Side::M, *o)).collect();
    assert!(outs.iter().all(|p| *p == outs[0]), "order-dependent: {outs:?}");
}
