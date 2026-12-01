//! Map-phase claim writer connecting [`super::RequalifyEngine`] to
//! [`crate::relocate::MigrateClaimBuilder`] (`WP-195.md` deliverable 7).

use std::collections::{BTreeMap, HashSet};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::{REF_BUILTIN, REF_DEPENDENT, REF_UNRESOLVED};
use slip_kiln::kiln::source::FileId;
use slip_kiln::written;
use slip_model::FileRef;
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

use crate::relocate::MigrateClaimBuilder;

use super::{
    AliasSource, CaptureSource, Decision, DependentRefInput, DirectiveSource, RequalifyEngine,
    ResolvedRefInput, cause,
};

/// Deterministic `m4.r1a.*` counters emitted by [`plan_requalify`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequalifyCounters {
    pub references_examined: u64,
    pub dependents_examined: u64,
    pub keeps_written: u64,
    pub edits_written: u64,
    pub refusals_written: u64,
    /// Rows of the unit's written-reference table that reached no decision
    /// (WP-195 fix round 2, ruling 0): a row neither decided, nor a duplicate
    /// of a decided row, nor a namespace component of a decided row's
    /// qualifier. Always 0; a non-zero value is a defect, and each such row
    /// is refused (SF-C1, cause `internal/default-reached`).
    pub defaults_reached: u64,
}

/// The key two rows of the written-reference table are duplicates by
/// (ruling 0; SF-C2): role, range, entity and every flag. A row that
/// differs from a decided row in any of them is decided itself, or refused.
type RowKey = (written::Role, u32, u32, Option<u32>, u8);

fn row_key(e: &slip_kiln::kiln::ast::written_refs::WrittenRef) -> RowKey {
    dedup_key(
        e.role,
        e.range.lo.to_raw(),
        e.range.hi.to_raw(),
        e.entity.map(slip_kiln::kiln::ast::ids::DeclId::index),
        e.flags,
    )
}

fn dedup_key(role: written::Role, lo: u32, hi: u32, entity: Option<u32>, flags: u8) -> RowKey {
    (role, lo, hi, entity, flags)
}

/// Ruling 0's accounting (SF-C1): `refuse(i)` for every row `i` that is
/// neither decided nor a component of a decided row (`state[i] == 0`) and
/// whose key no decided row has; returns how many there were.
fn refuse_unaccounted<K: Eq + Hash>(
    state: &[u8],
    keys: &[K],
    decided: &HashSet<K>,
    mut refuse: impl FnMut(usize) -> Result<(), String>,
) -> Result<u64, String> {
    let mut n = 0;
    for (i, k) in keys.iter().enumerate() {
        if state[i] == 0 && !decided.contains(k) {
            n += 1;
            refuse(i)?;
        }
    }
    Ok(n)
}

/// Process-wide sum of [`RequalifyCounters::defaults_reached`] over every
/// [`plan_requalify`] call (WP-195 fix round 2, ruling 0): the property test
/// over the index cases and the review probes reads it and requires 0.
static DEFAULTS_REACHED: AtomicU64 = AtomicU64::new(0);

/// The process-wide count of rows that reached no decision (see
/// [`RequalifyCounters::defaults_reached`]).
#[must_use]
pub fn defaults_reached_total() -> u64 {
    DEFAULTS_REACHED.load(Ordering::Relaxed)
}

/// Runs [`RequalifyEngine`] over every written reference and dependent name
/// of `unit`, appending `replace`, `keep`, and `refuse` claims (with pin sets)
/// and `m4.r1a.*` counters to `builder`.
///
/// Every row of the unit's table is accounted for (ruling 0): decided
/// itself, a duplicate of a decided row, or a namespace component of a
/// decided row's qualifier. A row left over is counted in
/// `m4.r1a.defaults_reached`.
///
/// # Errors
///
/// Returns `Err` if the rule is invalid, `unit` lacks written-reference tables,
/// a basis part fails to load, or a claim references a file absent from `files`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn plan_requalify<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    builder: &mut MigrateClaimBuilder,
) -> Result<RequalifyCounters, String> {
    let mut engine = RequalifyEngine::new(
        unit,
        rule,
        ownership,
        keys,
        basis,
        subject_path,
        capture,
        directives,
        aliases,
    )?;

    let mut counters = RequalifyCounters::default();
    let table = &unit.ast().written_refs;
    // Accounting (ruling 0): 0 = not reached, 1 = decided, 2 = covered as a
    // namespace component of a decided row.
    let mut state: Vec<u8> = vec![0; table.len()];
    // The key of every decided row: Kiln repeats a row for one written
    // name in a few forms (`all_written_refs` keeps the first); a repeat
    // that differs in any flag is not excused by it (SF-C2).
    let mut decided_keys: HashSet<RowKey> = HashSet::new();
    let key_of = |id: slip_kiln::kiln::ast::written_refs::WrittenRefId| row_key(table.get(id));
    let mut causes: BTreeMap<&'static str, u64> = BTreeMap::new();

    // 1. Resolved written references (every role; WP-176's `all_written_refs`).
    for r in written::all_written_refs(unit) {
        let input = ResolvedRefInput {
            id: r.id,
            role: r.role,
            name: r.name,
            first: r.first,
            referent: r.referent,
            found: r.found,
            enclosing: r.enclosing,
            global: r.global,
            how: r.how,
            using_directive: r.using_directive,
            found_in: r.found_in,
            using_shadow: r.using_shadow,
        };
        let decision = engine.decide_resolved(&input)?;
        if !matches!(decision, Decision::Component) {
            counters.references_examined += 1;
            state[r.id.index()] = 1;
            decided_keys.insert(key_of(r.id));
            for q in engine.qualifier_components(r.id) {
                if state[q.index()] == 0 {
                    state[q.index()] = 2;
                }
            }
        }
        emit_decision(decision, builder, files, &mut counters, &mut causes)?;
    }

    // 2. Dependent written names (with definition-context found sets, Kiln
    //    §18.12), built-in operator candidates, and unresolved / entity-less
    //    entries (SF3: never silently drop).
    let mut seen_dep = HashSet::new();
    for (id, e) in table.iter() {
        let is_unresolved = e.flags & REF_UNRESOLVED != 0;
        let builtin = e.flags & REF_BUILTIN != 0;
        if e.entity.is_some() && !is_unresolved && !builtin {
            continue;
        }
        let unresolved = !builtin && (is_unresolved || (e.flags & REF_DEPENDENT == 0));
        // SF-C2 (mutant C5): the dedup key holds every flag.
        if !seen_dep.insert(row_key(e)) {
            continue;
        }
        let input = DependentRefInput {
            id,
            role: e.role,
            name: e.range,
            enclosing: e.enclosing,
            unresolved,
            builtin,
            found_at_def: table.found_at_definition(id),
        };
        let decision = engine.decide_dependent(&input)?;
        counters.references_examined += 1;
        if !unresolved && !builtin {
            counters.dependents_examined += 1;
        }
        state[id.index()] = 1;
        decided_keys.insert(key_of(id));
        for q in engine.qualifier_components(id) {
            if state[q.index()] == 0 {
                state[q.index()] = 2;
            }
        }
        emit_decision(decision, builder, files, &mut counters, &mut causes)?;
    }

    // 3. Ruling 0: every row is accounted for; one that is not is refused
    //    (SF-C1: a default never passes silently).
    let ids: Vec<_> = table.iter().map(|(id, _)| id).collect();
    let keys: Vec<RowKey> = ids.iter().map(|&id| key_of(id)).collect();
    counters.defaults_reached = refuse_unaccounted(&state, &keys, &decided_keys, |i| {
        let decision = engine.refuse_unreached(ids[i]);
        emit_decision(decision, builder, files, &mut counters, &mut causes)
    })?;
    DEFAULTS_REACHED.fetch_add(counters.defaults_reached, Ordering::Relaxed);

    builder.add_counter("m4.r1a.references_examined", counters.references_examined);
    builder.add_counter("m4.r1a.dependents_examined", counters.dependents_examined);
    builder.add_counter("m4.r1a.keeps_written", counters.keeps_written);
    builder.add_counter("m4.r1a.edits_written", counters.edits_written);
    builder.add_counter("m4.r1a.refusals_written", counters.refusals_written);
    builder.add_counter("m4.r1a.defaults_reached", counters.defaults_reached);
    for c in cause::ALL {
        builder.add_counter(&cause::counter_name(c), causes.get(c).copied().unwrap_or(0));
    }

    Ok(counters)
}

fn emit_decision(
    decision: Decision,
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    counters: &mut RequalifyCounters,
    causes: &mut BTreeMap<&'static str, u64>,
) -> Result<(), String> {
    match decision {
        Decision::Component => {}
        Decision::Keep { vote, macro_keeps } => {
            if let Some(k) = vote {
                match k.accepts {
                    Some(piece) => builder.push_keep_accepting(
                        k.file,
                        k.lo,
                        k.hi,
                        k.tier,
                        k.macro_site,
                        piece,
                        files,
                    )?,
                    None => builder.push_keep(k.file, k.lo, k.hi, k.tier, k.macro_site, files)?,
                }
                counters.keeps_written += 1;
            }
            for mk in macro_keeps {
                builder.push_keep(mk.file, mk.lo, mk.hi, mk.tier, mk.macro_site, files)?;
                counters.keeps_written += 1;
            }
        }
        Decision::Replace(rep) => {
            let mut subj_keys = Vec::with_capacity(rep.subjects.len());
            for (k, disp) in rep.subjects {
                builder.ensure_subject(k, disp);
                subj_keys.push(k);
            }
            subj_keys.sort();
            subj_keys.dedup();
            builder.push_replace(
                rep.file,
                rep.lo,
                rep.hi,
                vec![rep.piece],
                subj_keys,
                rep.tier,
                rep.macro_site,
                files,
            )?;
            counters.edits_written += 1;
        }
        Decision::Refuse(refuse) => {
            let mut subj_keys = Vec::with_capacity(refuse.subjects.len());
            for (k, disp) in refuse.subjects {
                builder.ensure_subject(k, disp);
                subj_keys.push(k);
            }
            let mut pin_keys = Vec::with_capacity(refuse.pins.len());
            for (k, disp) in refuse.pins {
                builder.ensure_subject(k, disp);
                pin_keys.push(k);
            }
            subj_keys.extend(pin_keys.iter().copied());
            subj_keys.sort();
            subj_keys.dedup();
            pin_keys.sort();
            pin_keys.dedup();
            // A named cause (WP-195 fix round 3) is the claim's note.
            let notes = refuse.cause.map(|c| c.as_bytes().to_vec()).into_iter().collect();
            builder.push_refuse_noted(
                refuse.file,
                refuse.lo,
                refuse.hi,
                refuse.reason,
                subj_keys,
                pin_keys,
                refuse.tier,
                refuse.macro_site,
                notes,
                files,
            )?;
            if let Some(c) = refuse.cause {
                *causes.entry(c).or_insert(0) += 1;
            }
            counters.refusals_written += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::refuse_unaccounted;

    /// SF-C1: every unaccounted row is refused, and only those: a decided
    /// row (1), a component (2) and a row whose key a decided row has are
    /// accounted for.
    #[test]
    fn every_unaccounted_row_is_refused() {
        let state = [1, 0, 2, 0, 0];
        let keys = ["a", "b", "c", "a", "e"];
        let decided: HashSet<&str> = ["a"].into_iter().collect();
        let mut refused = Vec::new();
        let n = refuse_unaccounted(&state, &keys, &decided, |i| {
            refused.push(i);
            Ok(())
        })
        .unwrap();
        assert_eq!(n, 2);
        assert_eq!(refused, [1, 4]);
    }

    /// SF-C2 (mutant C5): rows of Kiln's table that differ only in a flag
    /// are not duplicates; the second is decided (or refused), never excused.
    /// Built from real `WrittenRef` rows, so it reaches `row_key` itself.
    #[test]
    fn rows_differing_in_a_flag_are_not_duplicates() {
        use slip_kiln::kiln::ast::written_refs::{
            REF_DEPENDENT, REF_MEMBER, REF_UNRESOLVED, RefLookup, RefQualifier, RefRole, WrittenRef,
        };
        use slip_kiln::kiln::source::{Loc, Span};
        let row = |flags| WrittenRef {
            range: Span::new(Loc::from_raw(3), Loc::from_raw(7)),
            entity: None,
            found: None,
            enclosing: None,
            qualifier: RefQualifier::NONE,
            role: RefRole::Expr,
            flags,
            how: RefLookup::None,
        };
        let key = |flags| super::row_key(&row(flags));
        assert_ne!(key(REF_DEPENDENT), key(REF_DEPENDENT | REF_UNRESOLVED));
        assert_ne!(key(REF_DEPENDENT), key(REF_DEPENDENT | REF_MEMBER));
        assert_eq!(key(REF_DEPENDENT), key(REF_DEPENDENT));
    }
}
