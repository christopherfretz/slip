//! The namespace-scope units of the entities and symbols of a unit
//! (`slip_model::migrate::symbols::Owners`, `spec/landed/migrate/WP-863.md`).

use std::collections::BTreeSet;

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::unit_symbols::Subject;
use slip_model::Digest;
use slip_model::migrate::symbols::Owners;

use super::{List, Touch};
use crate::keys::KeyRes;
use crate::query::{namespace_scope_unit_by, unit_id_of};
use crate::walk::Walk;

/// The owners of `members`, the entities with a row that is kept, and of the
/// names of `list` that are in no row: `named` are those that are in one. A
/// symbol has an owner only where a rule can move that unit.
pub(super) fn owners(
    w: &mut Walk<'_>,
    list: &List,
    touch: &mut Touch<'_>,
    members: &BTreeSet<(DeclId, Digest)>,
    named: &BTreeSet<&[u8]>,
) -> Owners {
    let mut out = Owners::default();
    for &(d, key) in members {
        if let Some((_, unit)) = unit(w, d).filter(|(u, _)| *u != d) {
            out.members.insert((key, unit));
        }
    }
    let mut symbols = BTreeSet::new();
    for ((of, _), name) in &list.names {
        // The list computes no name of a type.
        if let (Subject::Decl(d), Ok(name)) = (of, name)
            && !named.contains(name.as_bytes())
        {
            symbols.insert((*d, name.as_bytes()));
        }
    }
    for (d, symbol) in symbols {
        if let Some((_, unit)) = unit(w, d).filter(|(u, _)| touch.moves(*u)) {
            out.symbols.insert((symbol.to_vec(), unit));
        }
    }
    out
}

/// The namespace-scope unit that `d` is or is part of, and its unit id. What is
/// local to a function or an initialiser is of the unit that holds these. `None`
/// if the walk gave the unit no determinate key.
fn unit(w: &mut Walk<'_>, d: DeclId) -> Option<(DeclId, Digest)> {
    let d = w.entity(d);
    let local = w.is_local(d) && !w.is_local_extern(d);
    let holder = if local { crate::local::unit_of(w, d) } else { None };
    let unit = namespace_scope_unit_by(w.ast, &|x| w.entity(x), holder.unwrap_or(d));
    let Some(KeyRes::Key { id, cause: None, .. }) = w.known_key(unit) else { return None };
    unit_id_of(w, unit, id).map(|(id, _)| (unit, id))
}
