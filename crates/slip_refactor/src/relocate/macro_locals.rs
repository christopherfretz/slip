//! Fact kind 39: the file-local declarations that a read-only macro writes into an owned
//! opening, each with the units whose text names it (WP-1123, `spec/migrate.md` §2.2).
//!
//! The users are the holders of Kiln's written references (`written_refs`): a name in the
//! expansion of a macro has an entry as any other has, and its holder is the declaration
//! whose text the expansion is in.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::WrittenRefId;
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::whole_sets::WholeSets as _;
use slip_model::migrate::macro_locals::MacroLocal;

use super::holder::{Holder, HolderCache, RowHolders};
use super::{
    FileCache, NsCache, is_synthetic_or_invalid, keyless, namespace_scope_unit, unit_key_why,
};

pub(super) fn collect(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    namespaces: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, BTreeSet<MacroLocal>> {
    let (ast, sm) = (unit.ast(), unit.sm());
    // By the unit's declaration: each call that writes it, and its rows.
    let mut calls = HashMap::<DeclId, BTreeSet<(Vec<u8>, u64)>>::new();
    for d in ast.decls.ids() {
        let loc = ast.decls.get(d).loc();
        if !loc.is_macro()
            || is_synthetic_or_invalid(ast, d)
            || !namespaces.under_from(ast, d)
            || !keys.local_of_read_only_macro(d)
        {
            continue;
        }
        let Some((file, lo)) = sm.offset_of(sm.expansion_loc(loc)) else { continue };
        let Some(path) = files.path(file) else { continue };
        let at = (path.to_vec(), u64::from(lo));
        calls.entry(namespace_scope_unit(ast, keys, d)).or_default().insert(at);
    }
    if calls.is_empty() {
        return BTreeMap::new();
    }
    let refs = &ast.written_refs;
    // What the definition of a template finds is a use in its text too. A set that is not
    // whole has refused the unit already ([`keyless::use_ties`]).
    let found = refs.found_rows().iter().flat_map(|&(id, set)| {
        let decls = refs.whole_found_set(set).map(|set| set.decls).unwrap_or_default();
        decls.iter().map(move |found| (id, found.decl))
    });
    let written: BTreeSet<(WrittenRefId, DeclId)> =
        keyless::written_uses(ast).map(|of| (of.entry, of.entity)).chain(found).collect();
    let mut named_by = HashMap::<DeclId, BTreeSet<(slip_model::Digest, bool)>>::new();
    let mut holders = HolderCache::default();
    for (entry, entity) in written {
        let named = namespace_scope_unit(ast, keys, entity);
        if !calls.contains_key(&named) {
            continue;
        }
        let fixed = !is_written_in_owned_file(sm, files, refs.get(entry).range.lo);
        let of = RowHolders::for_entry(entry).resolve_holders(ast, refs, keys, &mut holders);
        for holder in of.into_iter().flatten() {
            let Holder::Unit(user) = holder else { continue };
            if user == named || !namespaces.under_from(ast, user) {
                continue;
            }
            if let Ok(key) = unit_key_why(ast, sm, keys, files, user) {
                named_by.entry(named).or_default().insert((key, fixed));
            }
        }
    }
    let mut out = BTreeMap::<Vec<u8>, BTreeSet<MacroLocal>>::new();
    for (local, calls) in calls {
        let Ok(unit) = unit_key_why(ast, sm, keys, files, local) else { continue };
        let users = named_by.remove(&local).unwrap_or_default();
        for (path, call) in calls {
            let row = MacroLocal { call, unit, users: users.clone() };
            out.entry(path).or_default().insert(row);
        }
    }
    out
}

/// Whether the characters of the name at `loc` are in an owned file: in its text, in an
/// argument of a macro or in the body of an owned one. Those that `##` makes are in none.
fn is_written_in_owned_file(sm: &SourceManager, files: &mut FileCache<'_>, loc: Loc) -> bool {
    let loc = sm.spelling_loc(loc);
    loc.is_valid()
        && !sm.is_written_in_scratch_space(loc)
        && sm.offset_of(loc).is_some_and(|(file, _)| files.is_owned(file))
}
